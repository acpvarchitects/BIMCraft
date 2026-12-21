use super::*;
use crate::engine::Session;
use crate::face::FaceId;
use crate::face_image::{Control, FaceImage};
use crate::graphics::Detail;
use crate::render::{self, View};
use crate::view3d::{Camera, Scene};
use serde_json::{Value, json};

fn wall(s: &mut Session, y: f64, start: f64, end: f64, arc: f64) -> Id {
    s.execute("wall", &json!({"points": [[start, y], [end, y]], "height": 3000, "arc": arc})).unwrap()["ids"][0].as_u64().unwrap()
}

fn run(s: &mut Session, command: &str, params: Value) -> Id {
    s.execute(command, &params).unwrap()["id"].as_u64().unwrap()
}

fn attach(s: &mut Session, host: Id) -> Id {
    let rgba = [230, 20, 40, 255].repeat(16);
    let png = render::rgba_png(4, 4, &rgba).unwrap();
    let picture = Picture::import("facade", &png).unwrap();
    let length = crate::walls::Axis::of(s.model.wall(host).unwrap()).length();
    let host = s.model.guid(host);
    s.model_mut().insert(Element::FaceImage(FaceImage {
        host,
        face: FaceId::Exterior,
        path: "facade.png".into(),
        controls: vec![
            Control { pixel: P2(0.0, 0.0), uv: P2(0.0, 3000.0) },
            Control { pixel: P2(4.0, 0.0), uv: P2(length, 3000.0) },
            Control { pixel: P2(0.0, 4.0), uv: P2(0.0, 0.0) },
        ],
        opacity: 0.5,
        picture: Some(picture),
    }))
}

fn sample(pixels: &[u8], width: u32, at: (f64, f64)) -> [u8; 3] {
    let height = pixels.len() / (width as usize * 4);
    assert!((0.0..f64::from(width)).contains(&at.0) && (0.0..height as f64).contains(&at.1), "sample outside picture at {at:?}");
    let k = (at.1 as usize * width as usize + at.0 as usize) * 4;
    pixels[k..k + 3].try_into().unwrap()
}

fn photo_tints(original: [u8; 3], tinted: [u8; 3]) {
    for (i, channel) in [230.0, 20.0, 40.0].into_iter().enumerate() {
        let expected = (f64::from(original[i]) + channel) / 2.0;
        assert!((f64::from(tinted[i]) - expected).abs() <= 2.0, "{original:?} with image: {tinted:?}");
    }
}

#[test]
fn photo_3d_follows_the_visible_face_in_parallel_and_perspective() {
    let mut s = Session::new();
    let host = wall(&mut s, 0.0, 0.0, 6000.0, 0.0);
    let foreground = wall(&mut s, 650.0, 4000.0, 4900.0, 0.0);
    s.execute("graphics", &json!({"view": "{3D}", "hide": ["levels"]})).unwrap();
    let unmarked = Scene::new(&s.model);
    let before = s.model.clone();
    let id = attach(&mut s, host);
    let scene = unmarked.update(&before, &s.model);
    let chart = s.model.face_chart(s.model.guid(host), FaceId::Exterior).unwrap();
    let look = Look::of_3d(&s.model);
    for cam in [
        Camera::parallel_at([3000.0, 7000.0, 1500.0], [3000.0, 0.0, 1500.0], 0.085, 640, 480),
        Camera::at([2750.0, 8500.0, 1800.0], [3000.0, 0.0, 1500.0], 25.0, 640, 480),
    ] {
        let original = unmarked.render_in(&cam, &[], &look);
        let tinted = scene.render_in(&cam, &[], &look);
        let at = |u| {
            let (x, y, _) = cam.project(chart.point(P2(u, 1450.0)));
            (x, y)
        };
        let face = at(2200.0);
        photo_tints(sample(&original.rgba, original.width, face), sample(&tinted.rgba, tinted.width, face));
        assert_eq!(tinted.pick(face.0, face.1), Some(host));
        let hidden = at(4500.0);
        assert_eq!(tinted.pick(hidden.0, hidden.1), Some(foreground));
        assert_eq!(sample(&original.rgba, original.width, hidden), sample(&tinted.rgba, tinted.width, hidden));
    }
    s.execute("graphics", &json!({"view":"{3D}", "hide_elements":[id]})).unwrap();
    let look = Look::of_3d(&s.model);
    let cam = Camera::parallel_at([3000.0, 7000.0, 1500.0], [3000.0, 0.0, 1500.0], 0.085, 640, 480);
    assert!(!crate::view3d::has_face_images(&s.model, &look));
    assert!(unmarked.render_in(&cam, &[], &look).rgba == scene.render_in(&cam, &[], &look).rgba, "the hidden photo changed the image");
}

#[test]
fn photo_follows_the_host_face_when_the_view_shows_parts() {
    let mut s = Session::new();
    let host = wall(&mut s, 0.0, 0.0, 6000.0, 0.0);
    let parts = s.execute("create_parts", &json!({"ids":[host]})).unwrap();
    let part = parts["ids"][0].as_u64().unwrap();
    let elevation = run(&mut s, "elevation", json!({"start":[6500,1800], "end":[-500,1800], "name":"Facade"}));
    for view in [json!("{3D}"), json!(elevation)] {
        s.execute("graphics", &json!({"view":view,"parts_visibility":"parts"})).unwrap();
    }

    let view = render::section_fit(&s.model, elevation, 640, 480);
    let (section_camera, _) = render::section_camera(&s.model, elevation, view).unwrap();
    let camera = Camera::parallel_at([3000.0, 7000.0, 1500.0], [3000.0, 0.0, 1500.0], 0.085, 640, 480);
    let chart = s.model.face_chart(s.model.guid(host), FaceId::Exterior).unwrap();
    let point = chart.point(P2(2200.0, 1450.0));
    let screen = |camera: &Camera| {
        let (x, y, _) = camera.project(point);
        (x, y)
    };
    let section = |m: &Model| {
        let (image, drawing) = render::section_picture_and_over(m, elevation, view, view, &[]);
        render::rgba(&drawing, image.as_ref()).unwrap()
    };
    let original = Scene::new(&s.model).render_in(&camera, &[], &Look::of_3d(&s.model));
    let original_section = section(&s.model);
    attach(&mut s, host);
    let look = Look::of_3d(&s.model);
    assert!(crate::view3d::has_face_images(&s.model, &look));
    let photographed = Scene::new(&s.model).render_in(&camera, &[], &look);
    let at = screen(&camera);
    assert_eq!(photographed.pick(at.0, at.1), Some(part));
    photo_tints(sample(&original.rgba, original.width, at), sample(&photographed.rgba, photographed.width, at));
    let at = screen(&section_camera);
    photo_tints(sample(&original_section, view.width, at), sample(&section(&s.model), view.width, at));

    s.execute("graphics", &json!({"view":"{3D}","hide_elements":[host]})).unwrap();
    assert!(!crate::view3d::has_face_images(&s.model, &Look::of_3d(&s.model)));
}

#[test]
fn elevation_photo_preserves_occlusion_and_survey_layering() {
    let mut s = Session::new();
    let host = wall(&mut s, 0.0, 0.0, 6000.0, 0.0);
    wall(&mut s, 650.0, 4000.0, 4900.0, 0.0);
    let id = run(&mut s, "elevation", json!({"start":[6500,1800], "end":[-500,1800], "name":"Facade"}));
    let view = render::section_fit(&s.model, id, 620, 420);
    let chart = s.model.face_chart(s.model.guid(host), FaceId::Exterior).unwrap();
    let (cam, _) = render::section_camera(&s.model, id, view).unwrap();
    let draw = |m: &Model| {
        let (image, d) = render::section_picture_and_over(m, id, view, view, &[]);
        render::rgba(&d, image.as_ref()).unwrap()
    };
    let original = draw(&s.model);
    attach(&mut s, host);
    let tinted = draw(&s.model);
    let clip = run(&mut s, "section", json!({"start":[6500,1800], "end":[-500,1800], "depth":1200}));
    let (_, clipped) = render::section_picture_and_over(&s.model, clip, view, view, &[]);
    assert!(!clipped.prims.iter().any(|p| matches!(p, Prim::Image { .. })));
    let at = |u| {
        let (x, y, _) = cam.project(chart.point(P2(u, 1450.0)));
        (x, y)
    };
    let face = at(2200.0);
    photo_tints(sample(&original, view.width, face), sample(&tinted, view.width, face));
    let hidden = at(4500.0);
    assert_eq!(sample(&original, view.width, hidden), sample(&tinted, view.width, hidden));

    run(&mut s, "survey_area", json!({"host": host, "face": "exterior", "outline": [[1900,1000],[2500,1000],[2500,1900],[1900,1900]]}));
    let surveyed = draw(&s.model);
    assert_eq!(sample(&surveyed, view.width, face), crate::graphics::colour_fill::NOT_SET);
}

#[test]
fn developed_photo_preserves_wall_stations_and_openings() {
    let mut s = Session::new();
    let host = wall(&mut s, 0.0, 0.0, 6000.0, 30.0);
    s.execute("type", &json!({"category":"door", "name":"Tall", "width":1000, "height":2100})).unwrap();
    run(&mut s, "door", json!({"wall":host, "offset":3000, "type":"Tall"}));
    let image = attach(&mut s, host);
    let chart = s.model.face_chart(s.model.guid(host), FaceId::Exterior).unwrap();
    let drawing = render::unrolled::draw(&s.model, &chart, 50.0, Detail::Fine, None);
    let view: View = drawing.view;
    let at = |u: f64| {
        let (x, y) = view.px(P2(-u * chart.station_scale(), 1450.0));
        (f64::from(x), f64::from(y))
    };
    let pixels = render::rgba(&drawing, None).unwrap();
    photo_tints([255; 3], sample(&pixels, view.width, at(1300.0)));
    assert_eq!(sample(&pixels, view.width, at(3000.0)), [255; 3]);
    assert!(
        !render::unrolled::draw(&s.model, &chart, 50.0, Detail::Fine, Some(image)).prims.iter().any(|p| matches!(p, Prim::Image { .. }))
    );
}

#[test]
fn photo_3d_follows_a_long_arc_without_painting_its_other_side_or_window_jamb() {
    use crate::walls::{self, Axis};

    let mut s = Session::new();
    let host = wall(&mut s, 0.0, -10_000_000.0, 10_000_000.0, 350.0);
    let axis = Axis::of(s.model.wall(host).unwrap());
    let stations = axis.stations(0.0, axis.length());
    assert_eq!(stations.len(), 721);
    s.execute("type", &json!({"category":"window", "name":"Opening", "width":1800, "height":1100, "sill":900})).unwrap();
    let window = run(&mut s, "window", json!({"wall":host, "offset":axis.length() / 2.0, "type":"Opening"}));
    s.execute("graphics", &json!({"view":"{3D}", "hide":["levels", "windows"]})).unwrap();
    let baseline = Scene::new(&s.model);
    attach(&mut s, host);
    let photographed = Scene::new(&s.model);
    let look = Look::of_3d(&s.model);
    let w = s.model.wall(host).unwrap();
    let (exterior, interior) = walls::faces(&s.model, w);
    let (a, b) = (stations[100], stations[101]);
    let target_at = |offset| (axis.at(a, offset) + axis.at(b, offset)) * 0.5;
    let outward = axis.tangent((a + b) * 0.5).perp();
    let at = (160.5, 120.5);
    let render_at = |p: P2, z, from: P2| {
        let eye = p + from * 1000.0;
        let cam = Camera::at([eye.0, eye.1, z], [p.0, p.1, z], 35.0, 320, 240);
        let bare = baseline.render_in(&cam, &[], &look);
        let with_photo = photographed.render_in(&cam, &[], &look);
        assert_eq!(with_photo.pick(at.0, at.1), Some(host));
        (sample(&bare.rgba, bare.width, at), sample(&with_photo.rgba, with_photo.width, at))
    };
    let on_photo = target_at(exterior);
    // This chord departs from the nominal face by more than the entire wall is thick.
    assert!(on_photo.dist(axis.at((a + b) * 0.5, exterior)) > exterior - interior);
    let (bare, with_photo) = render_at(on_photo, 1550.0, outward);
    photo_tints(bare, with_photo);
    let (bare, with_photo) = render_at(target_at(interior), 1550.0, outward * -1.0);
    assert_eq!(bare, with_photo);

    let e = s.model.elements.get(window).unwrap();
    let Element::Window(opening) = e else { panic!("expected window") };
    let hole = walls::hole(&s.model, w, e, opening).unwrap();
    let jamb = axis.at(hole.s0, (exterior + interior) * 0.5);
    let (bare, with_photo) = render_at(jamb, (hole.bottom + hole.top) * 0.5, axis.tangent(hole.s0));
    assert_eq!(bare, with_photo);
}
