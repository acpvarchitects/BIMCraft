use super::*;
use crate::engine::Session;
use crate::model::{Element, Id, MAX_COORD};
use serde_json::{Value, json};

fn pairs<const N: usize>(pixels: [P2; N], uv: impl Fn(P2) -> P2) -> [Control; N] {
    pixels.map(|pixel| Control { pixel, uv: uv(pixel) })
}

fn near(a: P2, b: P2) {
    assert!(a.dist(b) < 1e-7, "{a:?} should be near {b:?}");
}

#[test]
fn similarity_turns_and_scales_with_pixel_y_reversed() {
    let uv = |P2(x, y)| P2(120.0 + 2.0 * x + 3.0 * y, 250.0 + 3.0 * x - 2.0 * y);
    let transform = fit(&pairs([P2(10.0, 20.0), P2(45.0, 11.0)], uv)).unwrap();
    let pixel = P2(37.0, 60.0);
    near(transform.uv(pixel).unwrap(), uv(pixel));
    near(transform.pixel(uv(pixel)).unwrap(), pixel);
}

#[test]
fn affine_rectifies_shear() {
    let uv = |P2(x, y)| P2(50.0 + 3.0 * x + y, 500.0 + 2.0 * x - 4.0 * y);
    let transform = fit(&pairs([P2(10.0, 20.0), P2(45.0, 11.0), P2(13.0, 61.0)], uv)).unwrap();
    let pixel = P2(37.0, 60.0);
    near(transform.uv(pixel).unwrap(), uv(pixel));
    near(transform.pixel(uv(pixel)).unwrap(), pixel);
}

#[test]
fn homography_rectifies_perspective_in_both_directions() {
    let uv = |P2(x, y)| {
        let d = 1.0 + x / 1000.0 + y / 500.0;
        P2(500_000_000.0 + (3.0 * x + y) / d, 5000.0 + (2.0 * x - 4.0 * y) / d)
    };
    let mut controls = pairs([P2(10.0, 20.0), P2(45.0, 11.0), P2(13.0, 61.0), P2(67.0, 79.0)], uv);
    for _ in 0..controls.len() {
        let transform = fit(&controls).unwrap();
        let pixel = P2(37.0, 60.0);
        assert!(transform.uv(pixel).unwrap().dist(uv(pixel)) < 1e-6);
        assert!(transform.pixel(uv(pixel)).unwrap().dist(pixel) < 1e-6);
        controls.rotate_left(1);
    }
}

#[test]
fn invalid_reference_pairs_are_refused() {
    let flip = |P2(x, y)| P2(x, -y);
    let a = P2(5.0, 5.0);
    let b = P2(20.0, 5.0);
    let c = P2(20.0, 20.0);
    assert!(fit(&[]).is_err());
    assert!(fit(&pairs([a, a], flip)).is_err());
    assert!(fit(&pairs([a, b], |_| a)).is_err());
    assert!(fit(&pairs([P2(f64::NAN, 1.0), b], flip)).is_err());
    assert!(fit(&pairs([P2(-1.0, 10.0), b], flip)).is_err());
    assert!(fit(&pairs([a, b], |P2(x, y)| P2(MAX_COORD + x, y))).is_err());
    assert!(fit(&pairs([a, b, P2(11.0, 5.0)], flip)).is_err());
    assert!(fit(&pairs([a, b, c], |P2(x, _)| P2(x, 0.0))).is_err());
    assert!(fit(&pairs([a, b, c, P2(11.0, 5.0)], flip)).is_err());
    assert!(
        fit(&pairs([a, b, c, P2(5.0, 20.0)], |p| if p == c {
            flip(P2(5.0, 20.0))
        } else if p == P2(5.0, 20.0) {
            flip(c)
        } else {
            flip(p)
        }))
        .is_err()
    );
}

#[test]
fn a_pole_beyond_the_controls_cannot_cross_the_photo() {
    let uv = |P2(x, y)| P2(x, -y) * (1.0 / (1.0 - x / 15.0));
    let controls = pairs([P2(0.0, 0.0), P2(10.0, 0.0), P2(0.0, 10.0), P2(10.0, 10.0)], uv);
    let transform = fit(&controls).unwrap();
    assert!(transform.uv(P2(15.0, 8.0)).is_none());
    assert!(transform.uv(P2(20.0, 8.0)).is_none());
    assert!(transform.uv(P2(14.0, 8.0)).is_some());
    let photo = Picture::import_at("photo", &png(20, 20), 20).unwrap();
    assert!(check_picture(&transform, &controls, &photo).is_err());
}

#[test]
fn remapping_uses_an_affine_fit_if_the_face_coordinates_change_handedness_or_scale() {
    let mut s = Session::new();
    let wall = wall(&mut s);
    let uv = |P2(x, y)| P2(200.0 + 5.0 * x, 500.0 - 5.0 * y);
    let mut a = FaceImage {
        host: s.model.guid(wall),
        face: FaceId::Exterior,
        path: "wall.png".into(),
        controls: pairs([P2(5.0, 20.0), P2(5.0, 5.0)], uv).to_vec(),
        opacity: DEFAULT_OPACITY,
        picture: Some(Picture::import_at("wall.png", &png(30, 30), 30).unwrap()),
    };
    let translation = |p| p + P2(100.0, 200.0);
    a.map(translation);
    assert_eq!(a.controls.len(), 2);
    let pixel = P2(20.0, 10.0);
    let reflect_and_scale = |P2(x, y)| P2(6000.0 - 2.0 * x, y);
    a.map(reflect_and_scale);
    assert_eq!(a.controls.len(), 3);
    assert_eq!(a.controls[0].pixel, P2(5.0, 20.0));
    assert_eq!(a.controls[1].pixel, P2(5.0, 5.0));
    let fitted = fit(&a.controls).unwrap();
    near(fitted.uv(pixel).unwrap(), reflect_and_scale(translation(uv(pixel))));
    check_picture(&fitted, &a.controls, a.picture.as_ref().unwrap()).unwrap();
}

fn png(w: u32, h: u32) -> Vec<u8> {
    tiny_skia::Pixmap::new(w, h).unwrap().encode_png().unwrap()
}

fn photos(dir: &Path) -> PathBuf {
    fs::create_dir(dir.join("photos")).unwrap();
    fs::write(dir.join("photos/wall.png"), png(40, 30)).unwrap();
    dir.join("building.bimc")
}

#[test]
fn a_relative_photo_keeps_original_dimensions_and_rejects_bad_paths_and_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let project = photos(dir.path());
    let wide = dir.path().join("photos/wide.png");
    fs::write(wide, png(4097, 2)).unwrap();
    assert_eq!(load(&project, "photos/wide.png").unwrap().size(), (4097, 2));
    for path in ["/photos/wall.png", "../wall.png", "photos/../wall.png", "C:/wall.png", "photos", "photos/missing.png"] {
        assert!(load(&project, path).is_err(), "{path}");
    }
    let large = fs::File::create(dir.path().join("photos/large.png")).unwrap();
    large.set_len(texture::MAX_BYTES as u64 + 1).unwrap();
    assert!(load(&project, "photos/large.png").is_err());
    let mut oversized = png(1, 1);
    oversized[16..20].copy_from_slice(&16_000_001_u32.to_be_bytes());
    fs::write(dir.path().join("photos/too-many-pixels.png"), oversized).unwrap();
    assert!(load(&project, "photos/too-many-pixels.png").unwrap_err().contains("16000000 pixels"));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn neither_a_file_link_nor_a_directory_link_can_escape_the_project() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    photos(outside.path());
    symlink(outside.path().join("photos/wall.png"), dir.path().join("link.png")).unwrap();
    symlink(outside.path().join("photos"), dir.path().join("linked")).unwrap();
    let project = photos(dir.path());
    symlink("photos/wall.png", dir.path().join("inside.png")).unwrap();
    assert_eq!(load(&project, "inside.png").unwrap().size(), (40, 30));
    assert!(load(&project, "link.png").is_err());
    assert!(load(&project, "linked/wall.png").is_err());
}

fn run(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn wall(s: &mut Session) -> Id {
    run(s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000}))["ids"][0].as_u64().unwrap()
}

fn image(s: &Session, id: Id) -> &FaceImage {
    let Some(Element::FaceImage(a)) = s.model.elements.get(id) else { panic!("no face image {id}") };
    a
}

#[test]
fn face_image_command_creates_queries_and_edits_one_undoable_element() {
    let dir = tempfile::tempdir().unwrap();
    let project = photos(dir.path());
    let mut s = Session::new();
    let wall = wall(&mut s);
    let params = json!({"host": wall, "face": "exterior", "path": "photos/wall.png",
        "controls": [{"pixel": [0, 0], "uv": [100, 800]}, {"pixel": [40, 30], "uv": [500, 500]}]});
    assert!(s.execute("face_image", &params).is_err());
    run(&mut s, "save", json!({"path": project}));
    let created = run(&mut s, "face_image", params);
    let id = created["id"].as_u64().unwrap();
    assert!(created["conflict"].is_null());
    let query = run(&mut s, "face_image", json!({"id": id}));
    assert_eq!(query["id"], id);
    assert!(query["conflict"].is_null());
    assert_eq!(image(&s, id).opacity, DEFAULT_OPACITY);
    let edit = run(&mut s, "face_image", json!({"id": id, "opacity": 0.8}));
    assert!(edit["conflict"].is_null());
    assert_eq!(image(&s, id).opacity, 0.8);
    for edit in [
        json!({"id": id, "opacity": 1.1}),
        json!({"id": id, "opacity": null}),
        json!({"id": id, "face": "interior"}),
        json!({"id": id, "unknown": true}),
        json!({"id": id, "path": "photos/missing.png"}),
        json!({"id": id, "controls": [{"pixel": [41, 30], "uv": [500, 500]}, {"pixel": [0, 0], "uv": [100, 800]}]}),
    ] {
        assert!(s.execute("face_image", &edit).is_err(), "{edit}");
    }
    assert_eq!(image(&s, id).opacity, 0.8);
    assert_eq!(image(&s, id).path, "photos/wall.png");
    assert!(serde_json::to_value(image(&s, id)).unwrap().get("picture").is_none());
    run(&mut s, "undo", json!({}));
    assert_eq!(image(&s, id).opacity, DEFAULT_OPACITY);
}
