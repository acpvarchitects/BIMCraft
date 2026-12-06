use std::io::Write;
use std::path::Path;

use serde_json::{Value, json};

use super::{fails, near, run, session, wall, wall_of};
use crate::engine::Session;
use crate::geom::P2;
use crate::step::V;
use crate::walls::shape::{self, Face};

const FIT: &str = "fit_wall_face_to_cloud";

fn scan_file(path: &Path, points: impl IntoIterator<Item = [f64; 3]>) {
    let mut file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    for [x, y, z] in points {
        writeln!(file, "{x:.6} {y:.6} {z:.6}").unwrap();
    }
}

fn face_scan(s: &Session, wall: u64, face: Face, offset: impl Fn(f64, f64) -> f64) -> Vec<[f64; 3]> {
    let w = wall_of(s, wall);
    (0..=8)
        .flat_map(|u| (0..=6).map(move |v| (f64::from(u) * 500.0, f64::from(v) * 500.0)))
        .map(|(u, v)| shape::face_point_with_offset(&s.model, w, face, P2(u, v), offset(u, v)))
        .collect()
}

fn placed_scan(s: &mut Session, path: &Path, points: impl IntoIterator<Item = [f64; 3]>) -> u64 {
    scan_file(path, points);
    run(s, "point_cloud", json!({"path": path, "units": "mm", "origin": "file"}))["id"].as_u64().unwrap()
}

fn bulge(u: f64, v: f64) -> f64 {
    1.0 - ((u - 2000.0).abs() / 2000.0).max((v - 1500.0).abs() / 1500.0)
}

fn fit(s: &mut Session, id: u64, face: Face, cloud: u64, preview: bool) -> Value {
    run(s, FIT, json!({"id": id, "face": face, "cloud": cloud, "preview": preview}))
}

fn offset(s: &Session, id: u64, face: Face) -> f64 {
    shape::face_offset_at(&s.model, wall_of(s, id), face, P2(2000.0, 1500.0))
}

#[test]
fn a_two_sided_scan_fits_the_selected_nominal_face_and_exports_the_wall_body() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let exterior = face_scan(&s, id, Face::Exterior, |u, v| 90.0 * bulge(u, v));
    let interior = face_scan(&s, id, Face::Interior, |u, v| -45.0 * bulge(u, v));
    let cloud = placed_scan(&mut s, &dir.path().join("two-sides.xyz"), exterior.into_iter().chain(interior));
    let before = s.model.clone();
    let steps = s.undo_len();
    let preview =
        s.reading("test preview", |s| s.execute(FIT, &json!({"id": id, "face": "exterior", "cloud": cloud, "preview": true}))).unwrap();
    assert_eq!(*s.model, *before);
    assert_eq!(s.undo_len(), steps);
    assert_eq!(preview["preview"], true);
    assert_eq!(preview["changed"], true);
    assert_eq!(preview["matched_points"], 63);
    assert!(preview["coverage"].as_f64().unwrap() >= 0.95, "{preview}");
    assert!(preview["rms_mm"].as_f64().unwrap() < 15.0, "{preview}");
    assert!(preview["max_mm"].as_f64().unwrap() < 30.0, "{preview}");

    let mut applied = fit(&mut s, id, Face::Exterior, cloud, false);
    assert_eq!(applied["preview"], false);
    applied["preview"] = json!(true);
    assert_eq!(applied, preview);
    assert_eq!(s.undo_len(), steps + 1);
    assert!(near(offset(&s, id, Face::Exterior), 90.0, 20.0));
    assert!(wall_of(&s, id).shape.interior.is_none());
    let fitted_exterior = wall_of(&s, id).shape.exterior.clone();

    let other = fit(&mut s, id, Face::Interior, cloud, false);
    assert_eq!(other["matched_points"], 63);
    assert!(near(offset(&s, id, Face::Interior), -45.0, 10.0));
    assert_eq!(wall_of(&s, id).shape.exterior, fitted_exterior);
    assert!(super::meshes(&s, id, false).iter().all(|tris| !tris.is_empty() && super::closed(tris)));

    let bimc = dir.path().join("fit.bimc");
    run(&mut s, "save", json!({"path": bimc}));
    let mut restored = Session::new();
    run(&mut restored, "open", json!({"path": bimc}));
    assert_eq!(restored.model.elements.get(id), s.model.elements.get(id));
    assert_eq!(restored.model.elements.get(cloud), s.model.elements.get(cloud));
    assert_eq!(restored.model.guid(id), s.model.guid(id));

    let ifc = dir.path().join("fit.ifc");
    run(&mut restored, "save", json!({"path": ifc}));
    let step = crate::step::parse(&std::fs::read(ifc).unwrap()).unwrap();
    let entity = |arg: &V| match arg {
        V::Ref(id) => &step.entities[id],
        _ => panic!("expected an IFC entity reference"),
    };
    let wall = step.entities.values().find(|e| e.name == "IFCWALL").unwrap();
    let V::List(representations) = &entity(&wall.args[6]).args[2] else { panic!("expected wall representations") };
    let body = representations.iter().map(entity).find(|e| matches!(&e.args[1], V::Str(s) if s == "Body")).unwrap();
    let V::List(items) = &body.args[3] else { panic!("expected body representation items") };
    assert!(!items.is_empty() && items.iter().all(|v| entity(v).name == "IFCTRIANGULATEDFACESET"));
}

#[test]
fn refitting_with_a_second_scan_keeps_control_identities_smoothing_and_creases() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let first = face_scan(&s, id, Face::Exterior, |u, v| 50.0 * bulge(u, v));
    let second = face_scan(&s, id, Face::Exterior, |u, v| 120.0 * bulge(u, v));
    let first = placed_scan(&mut s, &dir.path().join("first.xyz"), first);
    let second = placed_scan(&mut s, &dir.path().join("replacement.xyz"), second);
    let face = Face::Exterior;
    fit(&mut s, id, face, first, false);
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": face, "at": [170, 235], "z": 7.0}));
    run(&mut s, "add_wall_face_split_line", json!({"id": id, "face": face, "a": [0, 0], "b": [170, 235]}));
    run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": face, "smooth": true}));
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": "interior", "at": [210, 405], "z": -5.0}));
    let before = wall_of(&s, id).shape.clone();
    let old_offset = offset(&s, id, face);
    let steps = s.undo_len();
    fit(&mut s, id, face, second, false);
    assert_eq!(s.undo_len(), steps + 1);
    let after = wall_of(&s, id).shape.clone();
    assert!(offset(&s, id, face) > old_offset + 50.0, "{old_offset}");
    assert_eq!(after.interior, before.interior);
    let old_face = before.exterior.as_ref().unwrap();
    let new_face = after.exterior.as_ref().unwrap();
    assert!(new_face.is_smooth());
    let (old, new) = (old_face.points().unwrap(), new_face.points().unwrap());
    assert_eq!(new.lines, old.lines);
    assert_eq!(new.points.len(), old.points.len());
    for (old, new) in old.points.iter().zip(&new.points) {
        assert_eq!((new.id, new.guid, new.at), (old.id, old.guid, old.at));
        if old.at == P2(170.0, 235.0) {
            assert_eq!(new.z, old.z);
        }
    }
    let same = fit(&mut s, id, face, second, false);
    assert_eq!(same["changed"], false, "{same}");
    assert_eq!(s.undo_len(), steps + 1);
    run(&mut s, "undo", json!({}));
    assert_eq!(wall_of(&s, id).shape, before);
    run(&mut s, "redo", json!({}));
    assert_eq!(wall_of(&s, id).shape, after);
}

#[test]
fn a_fit_uses_the_clouds_instance_transform_and_wall_local_coordinates() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = run(
        &mut s,
        "wall",
        json!({"points": [[8765, -2321], [11165, 879]], "type": "Thick", "location": "centre",
               "level": "Level 2", "base_offset": 350, "height": 3000}),
    )["ids"][0]
        .as_u64()
        .unwrap();
    let world = face_scan(&s, id, Face::Exterior, |_, _| 65.0);
    let placed_at = P2(7000.0, -1800.0);
    let level_z = s.model.own_base(wall_of(&s, id)) - 350.0;
    let raised = 180.0;
    let angle: f64 = 27.0;
    let (sin, cos) = angle.to_radians().sin_cos();
    // Generate the file coordinates by applying the inverse of the intended placement by hand.
    let raw = world
        .iter()
        .map(|&[x, y, z]| {
            let d = P2(x, y) - placed_at;
            [d.0 * cos + d.1 * sin, d.1 * cos - d.0 * sin, z - level_z - raised]
        })
        .collect::<Vec<_>>();
    // As the importer recentres its stored points, restore that centre by placing the instance at the world image of it.
    let origin: [f64; 3] = std::array::from_fn(|i| {
        (raw.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min) + raw.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max)) * 0.5
    });
    let at = placed_at + P2(origin[0] * cos - origin[1] * sin, origin[0] * sin + origin[1] * cos);
    let path = dir.path().join("placed.xyz");
    scan_file(&path, raw);
    let cloud = run(
        &mut s,
        "point_cloud",
        json!({"path": path, "units": "mm", "at": at, "angle": angle,
        "level": "Level 2", "offset": raised + origin[2]}),
    )["id"]
        .as_u64()
        .unwrap();
    let guid = s.model.guid(cloud);
    let reply = run(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": guid, "spacing": 500, "reach": 150}));
    assert!(reply["matched_points"].as_u64().unwrap() >= 50, "{reply}");
    assert!(near(offset(&s, id, Face::Exterior), 65.0, 2.0));
}

#[test]
fn a_fit_with_invalid_inputs_no_matches_or_negative_layer_thickness_refuses_the_edit() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new();
    run(
        &mut s,
        "type",
        json!({"category": "wall", "name": "Thin Variable Layer", "layers": [
            {"function": "finish", "thickness": 80, "variable": true},
            {"function": "structure", "thickness": 220}
        ]}),
    );
    let id = run(
        &mut s,
        "wall",
        json!({"points": [[0, 0], [4000, 0]], "type": "Thin Variable Layer", "location": "centre", "height": 3000}),
    )["ids"][0]
        .as_u64()
        .unwrap();
    let inward = face_scan(&s, id, Face::Exterior, |_, _| -110.0);
    let near = placed_scan(&mut s, &dir.path().join("too-far-in.xyz"), inward);
    let far = placed_scan(&mut s, &dir.path().join("far-away.xyz"), [[10_000.0, 10_000.0, 0.0], [10_500.0, 10_000.0, 500.0]]);
    let steps = s.undo_len();
    for preview in [true, false] {
        let e = fails(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": near, "preview": preview}));
        assert!(e.contains("variable layer"), "{e}");
        fails(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": far, "preview": preview}));
    }
    for (key, value) in [
        ("spacing", json!(0)),
        ("spacing", json!(1e-12)),
        ("reach", json!(-10)),
        ("preview", json!("yes")),
        ("cloud", json!(id)),
        ("typo", json!(true)),
    ] {
        let mut p = json!({"id": id, "face": "exterior", "cloud": near});
        p[key] = value;
        fails(&mut s, FIT, p);
    }
    assert_eq!(s.undo_len(), steps);
    assert!(wall_of(&s, id).shape.is_empty());
}
