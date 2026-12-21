//! A linked photo through project, host and export operations.
use crate::engine::Session;
use crate::face_image::FaceImage;
use crate::model::{Element, Id};
use serde_json::{Value, json};

fn run(s: &mut Session, c: &str, p: Value) -> Value {
    s.execute(c, &p).unwrap_or_else(|e| panic!("{c} {p}: {e}"))
}

fn saved() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new();
    run(&mut s, "save", json!({"path":dir.path().join("site.bimcraft")}));
    let mut photo = tiny_skia::Pixmap::new(32, 16).unwrap();
    photo.fill(tiny_skia::Color::from_rgba8(32, 125, 215, 255));
    photo.save_png(dir.path().join("survey.png")).unwrap();
    (dir, s)
}

fn add(s: &mut Session, host: Id, face: Value) -> Id {
    let controls = json!([{"pixel":[0,0],"uv":[300,140]},{"pixel":[32,0],"uv":[500,140]}]);
    run(s, "face_image", json!({"host":host,"face":face,"path":"survey.png","controls":controls,"opacity":0.65}))["id"].as_u64().unwrap()
}

fn wall(s: &mut Session) -> (Id, Id) {
    let host = run(s, "wall", json!({"points":[[0,0],[4000,0]],"arc":180,"height":3000}))["ids"][0].as_u64().unwrap();
    (host, add(s, host, json!("exterior")))
}

fn photo(s: &Session, id: Id) -> &FaceImage {
    let Some(Element::FaceImage(a)) = s.model.elements.get(id) else { panic!("no face image {id}") };
    a
}

fn corner(s: &Session, id: Id) -> [f64; 3] {
    let a = photo(s, id);
    let chart = s.model.face_chart(a.host, a.face).unwrap();
    chart.point(a.controls[0].uv)
}

#[test]
fn face_image_stays_on_its_host_through_move_copy_and_a_change_of_arc_station_scale() {
    let (_dir, mut s) = saved();
    let (host, id) = wall(&mut s);
    let before = corner(&s, id);
    let near = |p: [f64; 3], q: [f64; 3]| {
        for (x, y) in p.into_iter().zip(q) {
            assert!((x - y).abs() < 0.01, "{p:?} vs {q:?}");
        }
    };
    run(&mut s, "modify", json!({"id":host,"location":"interior-finish","keep":"body"}));
    near(corner(&s, id), before);
    assert_ne!(photo(&s, id).controls[0].uv.0, 300.0);
    run(&mut s, "move", json!({"ids":[host],"by":[0,1000]}));
    near(corner(&s, id), [before[0], before[1] + 1000.0, before[2]]);
    let made = run(&mut s, "copy", json!({"ids":[host],"by":[10000,0]}));
    let copied_host = made["ids"][0].as_u64().unwrap();
    let copy = made["ids"][1].as_u64().unwrap();
    assert_eq!(photo(&s, copy).host, s.model.guid(copied_host));
    near(corner(&s, copy), [before[0] + 10000.0, before[1] + 1000.0, before[2]]);
    run(&mut s, "delete", json!({"ids":[host]}));
    assert!(s.model.elements.get(id).is_none());
    assert!(photo(&s, copy).picture.is_some());
}

#[test]
fn losing_a_floor_side_keeps_the_image_and_reports_a_conflict() {
    let (_dir, mut s) = saved();
    let host = run(&mut s, "floor", json!({"boundary":[[0,0],[6000,0],[6000,4000],[0,4000]]}))["id"].as_u64().unwrap();
    let id = add(&mut s, host, json!({"side":3}));
    assert!(photo(&s, id).conflict(&s.model).is_none());
    run(&mut s, "modify", json!({"id":host,"boundary":[[0,0],[6000,0],[0,4000]]}));
    assert!(photo(&s, id).conflict(&s.model).is_some());
    assert!(run(&mut s, "face_image", json!({"id":id}))["conflict"].is_string());
    run(&mut s, "undo", json!({}));
    assert!(photo(&s, id).conflict(&s.model).is_none());
}

#[test]
fn face_image_open_reads_the_sidecar_without_embedding_it_and_keeps_a_missing_link() {
    let (dir, mut s) = saved();
    let original_images: Value = serde_json::from_str(&s.model.to_json().unwrap()).unwrap();
    let (_, id) = wall(&mut s);
    let path = dir.path().join("site.bimcraft");
    run(&mut s, "save", json!({"path":path}));
    let file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let a = &file["elements"][id.to_string()];
    assert_eq!(a["category"], "faceimage");
    assert_eq!(a["path"], "survey.png");
    assert!(a.get("picture").is_none());
    assert_eq!(file.get("images"), original_images.get("images"));
    let mut opened = Session::new();
    run(&mut opened, "open", json!({"path":path}));
    let image = photo(&opened, id);
    assert_eq!(image.picture.as_ref().unwrap().size(), (32, 16));
    assert_eq!(image.controls, photo(&s, id).controls);
    assert_eq!(image.opacity, 0.65);
    assert!(!opened.dirty());
    std::fs::remove_file(dir.path().join("survey.png")).unwrap();
    let mut missing = Session::new();
    let report = run(&mut missing, "open", json!({"path":path}));
    assert!(report["face_images_not_loaded"].as_array().is_some_and(|v| v.len() == 1), "{report}");
    assert!(photo(&missing, id).picture.is_none());
    assert!(photo(&missing, id).conflict(&missing.model).is_some());
    assert_eq!(missing.model.to_json().unwrap(), opened.model.to_json().unwrap());
}

#[test]
fn ifc_omits_face_images_and_reports_the_count_in_each_schema() {
    let (dir, mut s) = saved();
    wall(&mut s);
    for (format, label) in [("ifc4", "IFC4"), ("ifc4x3", "IFC4.3"), ("ifc2x3", "IFC2x3")] {
        let path = dir.path().join(format!("{format}.ifc"));
        let report = run(&mut s, "export", json!({"format":format,"path":path}));
        assert_eq!(report["warnings"], json!([{"format":label,"category":"faceimage","count":1}]));
        let text = std::fs::read_to_string(path).unwrap();
        assert!(!text.contains("survey.png"));
        assert!(text.contains("IFCWALL"));
    }
}

#[test]
fn face_image_needs_disk_access_only_for_a_new_path() {
    use crate::engine::{Files, find, touches_files};
    let cmd = find("face_image").unwrap();
    assert_eq!(touches_files(cmd, &json!({"path":"x.png"})), Some(Files::Read));
    assert_eq!(touches_files(cmd, &json!({"id":100003, "opacity":0.4})), None);
}

#[test]
fn saving_in_a_different_folder_resolves_the_photo_relative_to_the_copy() {
    let (dir, mut s) = saved();
    let (_, id) = wall(&mut s);
    let next = dir.path().join("copy");
    std::fs::create_dir(&next).unwrap();
    let report = run(&mut s, "save", json!({"path":next.join("copy.bimcraft")}));
    assert!(report["face_images_not_loaded"].as_array().is_some_and(|v| v.len() == 1), "{report}");
    assert!(photo(&s, id).picture.is_none());
    assert!(!s.dirty());
}

#[test]
fn saving_in_a_different_folder_rebinds_undo_and_redo_photos() {
    let (dir, mut s) = saved();
    let (_, id) = wall(&mut s);
    run(&mut s, "face_image", json!({"id":id,"opacity":0.8}));
    run(&mut s, "undo", json!({}));
    let next = dir.path().join("copy");
    std::fs::create_dir(&next).unwrap();
    let mut replacement = tiny_skia::Pixmap::new(32, 16).unwrap();
    replacement.fill(tiny_skia::Color::from_rgba8(230, 15, 75, 255));
    let sidecar = next.join("survey.png");
    replacement.save_png(&sidecar).unwrap();
    run(&mut s, "save", json!({"path":next.join("copy.bimcraft")}));
    std::fs::remove_file(sidecar).unwrap();

    run(&mut s, "redo", json!({}));
    assert_eq!(photo(&s, id).opacity, 0.8);
    assert_eq!(&photo(&s, id).picture.as_ref().unwrap().pixels().2[..3], &[230, 15, 75]);
    run(&mut s, "undo", json!({}));
    assert_eq!(photo(&s, id).opacity, 0.65);
    assert_eq!(&photo(&s, id).picture.as_ref().unwrap().pixels().2[..3], &[230, 15, 75]);
}

#[test]
fn linked_placements_share_pixels_and_the_clipboard_reuses_them() {
    let (_dir, mut s) = saved();
    let (host, first) = wall(&mut s);
    let controls = &photo(&s, first).controls;
    let params = json!({"host":host,"face":"interior","path":"./survey.png","controls":controls});
    let second = run(&mut s, "face_image", params)["id"].as_u64().unwrap();
    let allocation = |s: &Session, id| photo(s, id).picture.as_ref().unwrap().pixels().2.as_ptr();
    assert_eq!(allocation(&s, first), allocation(&s, second));

    run(&mut s, "copy_to_clipboard", json!({"ids":[host],"view":"Level 1"}));
    let pasted = run(&mut s, "paste", json!({"by":[8000,0],"view":"Level 1"}));
    let ids = pasted["ids"].as_array().unwrap();
    let pasted_host = ids.iter().filter_map(Value::as_u64).find(|id| s.model.wall(*id).is_some()).unwrap();
    assert_ne!(pasted_host, host);
    assert_eq!(s.model.wall(pasted_host).unwrap().start.0, 8000.0);
    let images: Vec<Id> =
        ids.iter().filter_map(Value::as_u64).filter(|id| matches!(s.model.elements.get(*id), Some(Element::FaceImage(_)))).collect();
    assert_eq!(images.len(), 2);
    for id in images {
        assert_eq!(photo(&s, id).host, s.model.guid(pasted_host));
        assert_eq!(allocation(&s, id), allocation(&s, first));
    }
}

#[test]
fn cutting_the_last_placement_then_pasting_reuses_its_photo() {
    let (dir, mut s) = saved();
    let (host, id) = wall(&mut s);
    let pixels = photo(&s, id).picture.as_ref().unwrap().pixels().2.as_ptr();
    run(&mut s, "cut_to_clipboard", json!({"ids":[host],"view":"Level 1"}));
    assert!(s.model.elements.get(host).is_none());
    assert!(s.model.elements.get(id).is_none());
    std::fs::remove_file(dir.path().join("survey.png")).unwrap();
    let pasted = run(&mut s, "paste", json!({"by":[8000,0],"view":"Level 1"}));
    let found = s.model.rare("faceimage");
    assert_eq!(found.len(), 1);
    assert!(pasted["ids"].as_array().unwrap().iter().any(|id| id.as_u64() == Some(found[0])));
    let image = photo(&s, found[0]);
    assert_eq!(s.model.wall(image.host).unwrap().start.0, 8000.0);
    assert_eq!(image.picture.as_ref().unwrap().pixels().2.as_ptr(), pixels);
}

#[test]
fn face_image_commands_enforce_the_same_link_count_as_open() {
    let (dir, mut s) = saved();
    let (host, first) = wall(&mut s);
    let controls = photo(&s, first).controls.clone();
    let original = dir.path().join("survey.png");
    for i in 1..crate::texture::MAX_IMAGES {
        let link = format!("survey-{i}.png");
        std::fs::copy(&original, dir.path().join(&link)).unwrap();
        run(&mut s, "face_image", json!({"host":host,"face":"exterior","path":link,"controls":controls}));
    }
    std::fs::copy(&original, dir.path().join("one-too-many.png")).unwrap();
    let too_many = s.execute("face_image", &json!({"host":host,"face":"exterior","path":"one-too-many.png","controls":controls}));
    assert!(too_many.is_err());
    run(&mut s, "save", json!({}));
    let mut opened = Session::new();
    let reply = run(&mut opened, "open", json!({"path":dir.path().join("site.bimcraft")}));
    assert!(reply.get("face_images_not_loaded").is_none());
    assert_eq!(opened.model.rare("faceimage").len(), crate::texture::MAX_IMAGES);
}
