//! Wall face shaping through the contextual tools in the project desktop.

use super::*;
use crate::shape::Sub;
use crate::wall_face_shape::{Mode, Pick};
use bimcraft_core::model::{Shape, TOL};
use bimcraft_core::view3d::{Camera, Scene};
use bimcraft_core::walls::shape::{Face, FaceShape, face_offsets, face_point, face_point_with_offset, variable_layer};
use std::path::Path;

const WALL: &str = r#"type {"category":"wall","name":"Historic","layers":[{"function":"finish","thickness":30},{"function":"structure","thickness":270}]}
wall {"points":[[0,0],[6000,0]],"type":"Historic","height":3200}"#;

fn wall_face<'a>(h: &'a Harness<'_, BimApp>, id: Id, face: Face) -> Option<&'a FaceShape> {
    h.state().session.model.wall(id)?.shape.face(face).as_ref()
}

fn face_shape<'a>(h: &'a Harness<'_, BimApp>, id: Id, face: Face) -> Option<&'a Shape> {
    wall_face(h, id, face)?.points()
}

fn look_at_wall(h: &mut Harness<BimApp>, azimuth: f64) {
    let mut cam = h.state().orbit.camera.expect("a fitted camera");
    (cam.azimuth, cam.elevation) = (azimuth, 15.0);
    h.state_mut().orbit.camera = Some(cam);
    h.run();
}

fn click_face(h: &mut Harness<BimApp>, id: Id, face: Face, q: P2) {
    let app = h.state();
    let m = &app.session.model;
    let at = app.screen3(face_point(m, m.wall(id).unwrap(), face, q));
    click_at(h, at);
}

fn shaped_wall() -> (Harness<'static, BimApp>, Id) {
    let mut h = wide(WALL);
    let id = ids(&h, "wall")[0];
    let app = h.state_mut();
    assert!(app.run("add_wall_face_point", json!({"id": id, "face": "exterior", "at": [1700, 1400], "z": 60})).is_some());
    assert!(app.run("add_wall_face_split_line", json!({"id": id, "face": "exterior", "a": [1700, 1400], "b": [3900, 2100]})).is_some());
    assert!(app.run("add_wall_face_point", json!({"id": id, "face": "interior", "at": [3100, 1600], "z": 25})).is_some());
    h.run();
    click(&mut h, P2(3000.0, 0.0));
    assert_eq!(h.state().selection, [id]);
    press(&mut h, "Mode ▾");
    press(&mut h, "Modify Sub Elements");
    assert_eq!(h.state().sheet, Sheet::View3D);
    if std::env::var_os("BIMCRAFT_HBIM_DUMP").is_some() {
        h.set_size(vec2(1600.0, 1000.0));
    }
    look_at_wall(&mut h, 65.0);
    (h, id)
}

fn capture_grip(h: &mut Harness<BimApp>, name: &str) {
    if let Some(folder) = std::env::var_os("BIMCRAFT_HBIM_DUMP") {
        std::fs::create_dir_all(&folder).unwrap();
        h.render().unwrap().save(Path::new(&folder).join(name)).unwrap();
    }
}

fn fit_apply_disabled(h: &Harness<BimApp>) -> bool {
    use egui_kittest::kittest::NodeT;

    let from = h.get_by_role_and_label(Role::TextInput, "Search Distance").rect().center();
    h.get_all_by_role_and_label(Role::Button, "Apply")
        .min_by(|a, b| a.rect().center().distance(from).total_cmp(&b.rect().center().distance(from)))
        .unwrap()
        .accesskit_node()
        .is_disabled()
}

fn projected(h: &Harness<BimApp>, id: Id, q: P2, offset: f64) -> Pos2 {
    let model = &h.state().session.model;
    h.state().screen3(face_point_with_offset(model, model.wall(id).unwrap(), Face::Exterior, q, offset))
}

fn hold_drag(h: &mut Harness<BimApp>, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.run();
    h.event(button(from, true));
    h.run();
    for t in [0.5, 1.0] {
        h.hover_at(from.lerp(to, t));
        h.run();
    }
}

fn release_drag(h: &mut Harness<BimApp>, at: Pos2) {
    h.event(button(at, false));
    h.run();
}

fn unselected_wall_picture(h: &mut Harness<BimApp>) -> (image::RgbaImage, Camera, egui::Rect) {
    let app = h.state_mut();
    let selection = std::mem::take(&mut app.selection);
    let tool = std::mem::replace(&mut app.tool, Tool::Modify);
    h.hover_at(Pos2::ZERO);
    h.run();
    let camera = h.state().orbit.camera.unwrap();
    let view = h.state().orbit.rect;
    let picture = h.render().unwrap();
    let app = h.state_mut();
    (app.selection, app.tool) = (selection, tool);
    h.run();
    (picture, camera, view)
}

fn wall_surface_in_picture(scene: &Scene, id: Id, q: P2) -> f64 {
    let camera = Camera {
        azimuth: 90.0,
        elevation: 0.0,
        scale: 0.06,
        target: [3000.0, 0.0, 1600.0],
        width: 420,
        height: 240,
        lens: None,
        oblique: None,
    };
    let (x, y, _) = camera.project([q.0, 0.0, q.1]);
    let picture = scene.render(&camera, &[]);
    let hit = scene.surface_in(&picture, &camera, (x, y)).expect("the wall face drawn here");
    assert_eq!(hit.id, id);
    hit.at[1]
}

#[test]
fn a_wall_face_can_be_smoothed_from_shape_editing_and_still_edited_with_its_grips() {
    use egui_kittest::kittest::NodeT;
    use image::GenericImage;

    let (mut h, id) = shaped_wall();
    h.set_size(vec2(1280.0, 800.0));
    h.run();
    let face = Face::Exterior;
    let toggle = "Smooth Surface";
    assert!(h.get_by_label(toggle).accesskit_node().is_disabled());
    press(&mut h, "Interior Face");
    assert_eq!(h.state().tool, Tool::WallFaceShape(id, Mode::Modify(Some(Pick { face: Face::Interior, sub: None }))));
    assert!(!h.get_by_label(toggle).accesskit_node().is_disabled());

    let point = projected(&h, id, P2(1700.0, 1400.0), 60.0);
    click_at(&mut h, point);
    type_into(&mut h, "Offset:", "550");
    key(&mut h, Key::Enter);
    let plain = Arc::clone(&h.state().session.model);
    let controls = face_shape(&h, id, face).unwrap().clone();
    assert_eq!(controls.points[0].z, 550.0);
    let history = h.state().session.history().len();
    let plain_scene = Arc::clone(&h.state().orbit.scene.as_ref().unwrap().1);
    let dump = std::env::var_os("BIMCRAFT_HBIM_DUMP");
    let faceted_picture = dump.as_ref().map(|_| unselected_wall_picture(&mut h));

    click_face(&mut h, id, face, P2(1000.0, 2400.0));
    assert_eq!(h.state().tool, Tool::WallFaceShape(id, Mode::Modify(Some(Pick { face, sub: None }))));
    let checkbox = h.get_by_label(toggle);
    assert!(!checkbox.accesskit_node().is_disabled());
    assert!(h.state().options_rect.contains_rect(checkbox.rect()));
    assert!(h.state().view_rect.contains_rect(h.state().options_rect));
    press(&mut h, toggle);

    let smoothed = Arc::clone(&h.state().session.model);
    let smooth_wall = smoothed.wall(id).unwrap();
    let plain_wall = plain.wall(id).unwrap();
    assert_eq!(smooth_wall.shape.face(face), &Some(FaceShape::Smooth(controls.clone())));
    assert_eq!(smooth_wall.shape.interior, plain_wall.shape.interior);
    assert_eq!(h.state().session.history().len(), history + 1);
    let smooth_offset = face_offsets(&smoothed, smooth_wall, face);
    let faceted_offset = face_offsets(&plain, plain_wall, face);
    let sample = [P2(1100.0, 1100.0), P2(1400.0, 800.0), P2(1800.0, 1800.0), P2(3000.0, 1200.0), P2(3700.0, 1500.0)]
        .into_iter()
        .max_by(|&a, &b| (smooth_offset(a) - faceted_offset(a)).abs().total_cmp(&(smooth_offset(b) - faceted_offset(b)).abs()))
        .unwrap();
    let displayed_faceted = wall_surface_in_picture(&plain_scene, id, sample);
    let smooth_scene = &h.state().orbit.scene.as_ref().unwrap().1;
    let displayed_smooth = wall_surface_in_picture(smooth_scene, id, sample);
    assert!((displayed_smooth - displayed_faceted - (smooth_offset(sample) - faceted_offset(sample))).abs() < 1.0);
    assert!((displayed_smooth - displayed_faceted).abs() > 5.0);

    if let (Some(folder), Some((faceted, camera, view))) = (dump, faceted_picture) {
        let (smooth, smooth_camera, smooth_view) = unselected_wall_picture(&mut h);
        assert_eq!((camera, view), (smooth_camera, smooth_view));
        let mut comparison = image::RgbaImage::new(faceted.width() + smooth.width(), faceted.height());
        comparison.copy_from(&faceted, 0, 0).unwrap();
        comparison.copy_from(&smooth, faceted.width(), 0).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        comparison.save(Path::new(&folder).join("iw3-smooth-wall.png")).unwrap();
    }

    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(wall_face(&h, id, face), Some(&FaceShape::Points(controls.clone())));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    h.run();
    assert_eq!(wall_face(&h, id, face), Some(&FaceShape::Smooth(controls.clone())));

    let point = &controls.points[0];
    let from = projected(&h, id, point.at, point.z);
    let to = projected(&h, id, P2(2300.0, 1900.0), point.z);
    hold_drag(&mut h, from, to);
    let preview = h.state().orbit.wall_grip_preview_shape().expect("a smooth surface drag preview").clone();
    assert_eq!(face_shape(&h, id, face), Some(&controls));
    release_drag(&mut h, to);
    assert_eq!(wall_face(&h, id, face), Some(&FaceShape::Smooth(preview.clone())));
    assert_eq!(preview.points[0].id, point.id);
    assert_eq!(preview.lines[0].a, preview.points[0].at);
    assert_eq!(preview.lines[0].id, controls.lines[0].id);
    assert_eq!(h.state().session.history().len(), history + 2);

    type_into(&mut h, "Offset:", "650");
    key(&mut h, Key::Enter);
    assert_eq!(wall_face(&h, id, face), Some(&FaceShape::Smooth(preview.raised(preview.points[0].at, 650.0))));

    let line = &preview.lines[0];
    click_face(&mut h, id, face, (line.a + line.b) * 0.5);
    assert_eq!(h.state().tool, Tool::WallFaceShape(id, Mode::Modify(Some(Pick { face, sub: Some(Sub::Edge(line.a, line.b)) }))));
    key(&mut h, Key::Delete);
    let current = wall_face(&h, id, face).unwrap();
    assert!(current.is_smooth() && current.points().unwrap().lines.is_empty());
}

#[test]
fn dragging_a_wall_face_point_moves_its_split_endpoint_in_one_undo_step() {
    let (mut h, id) = shaped_wall();
    let face = Face::Exterior;
    let before = face_shape(&h, id, face).unwrap().clone();
    let interior = face_shape(&h, id, Face::Interior).unwrap().clone();
    let history = h.state().session.history().len();
    let camera = h.state().orbit.camera;
    let point = &before.points[0];
    let original = &before.lines[0];
    assert_eq!(point.at, P2(1700.0, 1400.0));
    assert!(point.id != 0 && !point.guid.is_nil() && original.id != 0 && !original.guid.is_nil());
    let target = P2(2700.0, 1850.0);
    let from = projected(&h, id, point.at, point.z);
    let to = projected(&h, id, target, point.z);

    hold_drag(&mut h, from, to);
    assert!(h.state().orbit.wall_grip_active());
    let preview = h.state().orbit.wall_grip_preview_shape().expect("a valid shape while the grip is held");
    let preview_at = preview.points[0].at;
    assert!(preview_at.dist(target) < 10.0, "{preview:?}");
    assert_eq!(preview, &before.moved(point.at, preview_at));
    assert_eq!(face_shape(&h, id, face), Some(&before));
    assert_eq!(h.state().session.history().len(), history);
    assert_eq!(h.state().orbit.camera, camera);
    capture_grip(&mut h, "iw5-wall-face-drag.png");

    // Feed the release and the next move into the same egui frame.
    let after_release = projected(&h, id, P2(3400.0, 1300.0), point.z);
    h.input_mut().events.extend([button(to, false), Event::PointerMoved(after_release)]);
    h.run();
    assert!(!h.state().orbit.wall_grip_active());
    assert!(h.state().orbit.wall_grip_preview_shape().is_none());
    let shape = face_shape(&h, id, face).unwrap();
    let moved = &shape.points[0];
    assert_eq!(moved.at, preview_at, "{}", h.state().status.text);
    assert_eq!((moved.id, moved.guid, moved.z), (point.id, point.guid, point.z));
    assert_eq!(shape.points[1..], before.points[1..]);
    let line = &shape.lines[0];
    assert_eq!((line.id, line.guid, line.a, line.b), (original.id, original.guid, moved.at, original.b));
    assert_eq!(face_shape(&h, id, Face::Interior), Some(&interior));
    assert_eq!(h.state().selection, [id]);
    assert_eq!(h.state().orbit.camera, camera);
    assert_eq!(h.state().session.history().len(), history + 1);
    let after = shape.clone();

    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(face_shape(&h, id, face), Some(&before));
    assert_eq!(h.state().session.history().len(), history);
    assert_eq!(h.state().tool, Tool::WallFaceShape(id, Mode::Modify(Some(Pick { face, sub: Some(Sub::Point(point.at)) }))));

    h.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    h.run();
    assert_eq!(face_shape(&h, id, face), Some(&after));
    assert_eq!(h.state().session.history().len(), history + 1);
    assert_eq!(h.state().tool, Tool::WallFaceShape(id, Mode::Modify(Some(Pick { face, sub: Some(Sub::Point(preview_at)) }))));

    type_into(&mut h, "Offset:", "85");
    key(&mut h, Key::Enter);
    assert_eq!(face_shape(&h, id, face), Some(&after.raised(preview_at, 85.0)));
}

#[test]
fn the_wall_face_normal_grip_changes_only_offset_and_numeric_offset_still_works() {
    let (mut h, id) = shaped_wall();
    let face = Face::Exterior;
    let before = face_shape(&h, id, face).unwrap().clone();
    let point = &before.points[0];
    let at = projected(&h, id, point.at, point.z);
    click_at(&mut h, at);
    let grip = {
        let app = h.state();
        let screen = |p| app.screen3(p);
        let view = crate::wall_face_shape::View::new(&app.session.model, id, &screen).unwrap();
        view.normal_handle(face, point.at).expect("a normal grip on the picked point").1
    };
    let offset = point.z + 300.0;
    let to = grip + (projected(&h, id, point.at, offset) - at);
    let history = h.state().session.history().len();
    hold_drag(&mut h, grip, to);
    let preview = h.state().orbit.wall_grip_preview_shape().expect("an offset preview");
    let readout = h.state().session.model.length(preview.points[0].z);
    assert!(painted(&h).contains(&readout), "{readout}");
    capture_grip(&mut h, "iw5-wall-face-offset.png");
    release_drag(&mut h, to);
    let changed = face_shape(&h, id, face).unwrap();
    assert!((changed.points[0].z - offset).abs() < 5.0, "{changed:?}, {}", h.state().status.text);
    assert_eq!(changed, &before.raised(point.at, changed.points[0].z));
    assert_eq!(h.state().session.history().len(), history + 1);

    type_into(&mut h, "Offset:", "-30");
    key(&mut h, Key::Enter);
    assert_eq!(face_shape(&h, id, face).unwrap(), &before.raised(point.at, -30.0));
    assert_eq!(h.state().session.history().len(), history + 2);
}

#[test]
fn an_invalid_or_cancelled_wall_face_drag_does_not_change_the_shape() {
    let (mut h, id) = shaped_wall();
    let face = Face::Exterior;
    let before = face_shape(&h, id, face).unwrap().clone();
    let point = &before.points[0];
    let history = h.state().session.history().len();
    let from = projected(&h, id, point.at, point.z);
    // Both endpoints would occupy the same face coordinates.
    let duplicate = projected(&h, id, before.lines[0].b, point.z);
    hold_drag(&mut h, from, duplicate);
    assert!(h.state().orbit.wall_grip_active());
    let preview = h.state().orbit.wall_grip_preview_shape().expect("a candidate shown at the invalid position");
    assert!(preview.lines[0].a.dist(preview.lines[0].b) <= TOL, "{preview:?}");
    assert_eq!(face_shape(&h, id, face), Some(&before));
    assert_eq!(h.state().session.history().len(), history);
    release_drag(&mut h, duplicate);
    assert!(h.state().orbit.wall_grip_preview_shape().is_none());
    assert!(h.state().status.error, "{}", h.state().status.text);
    assert_eq!(face_shape(&h, id, face), Some(&before));
    assert_eq!(h.state().session.history().len(), history);

    let inside = projected(&h, id, P2(2700.0, 1850.0), point.z);
    hold_drag(&mut h, from, inside);
    assert!(h.state().orbit.wall_grip_active());
    assert!(h.state().orbit.wall_grip_preview_shape().is_some());
    key(&mut h, Key::Escape);
    assert!(!h.state().orbit.wall_grip_active());
    assert!(h.state().orbit.wall_grip_preview_shape().is_none());
    release_drag(&mut h, inside);
    assert_eq!(face_shape(&h, id, face), Some(&before));
    assert_eq!(h.state().session.history().len(), history);
}

#[test]
fn wall_face_shape_editing_launches_from_plan_and_edits_the_side_clicked_in_3d() {
    let mut h = wide(WALL);
    let id = ids(&h, "wall")[0];
    let face = Face::Exterior;
    click(&mut h, P2(3000.0, 0.0));
    assert_eq!(h.state().selection, [id]);
    press(&mut h, "Mode ▾");
    press(&mut h, "Add Point");
    assert_eq!(h.state().sheet, Sheet::View3D);
    look_at_wall(&mut h, 90.0);

    type_into(&mut h, "Offset from Surface:", "60");
    let first = P2(1700.0, 1400.0);
    click_face(&mut h, id, face, first);
    let points = &face_shape(&h, id, face).unwrap_or_else(|| panic!("{}", h.state().status.text)).points;
    assert_eq!(points.len(), 1);
    assert!(points[0].at.dist(first) < 10.0);
    assert_eq!(points[0].z, 60.0);
    let first = points[0].at;
    let identity = points[0].id;
    assert!(face_shape(&h, id, Face::Interior).is_none());

    press(&mut h, "Add Split Line");
    click_face(&mut h, id, face, first);
    look_at_wall(&mut h, 270.0);
    click_face(&mut h, id, Face::Interior, P2(3900.0, 2100.0));
    assert!(h.state().status.error);
    assert!(face_shape(&h, id, face).unwrap().lines.is_empty());
    assert!(face_shape(&h, id, Face::Interior).is_none());

    look_at_wall(&mut h, 90.0);
    click_face(&mut h, id, face, P2(3900.0, 2100.0));
    let shape = face_shape(&h, id, face).unwrap();
    assert_eq!(shape.lines.len(), 1, "{}", h.state().status.text);
    assert_eq!(shape.lines[0].a, first);
    assert!(shape.lines[0].b.dist(P2(3900.0, 2100.0)) < 10.0);

    press(&mut h, "Modify Sub Elements");
    click_face(&mut h, id, face, first);
    type_into(&mut h, "Offset:", "85");
    key(&mut h, Key::Enter);
    let point = &face_shape(&h, id, face).unwrap().points[0];
    assert_eq!((point.id, point.z), (identity, 85.0), "{}", h.state().status.text);
    if let Ok(folder) = std::env::var("BIMCRAFT_HBIM_DUMP") {
        std::fs::create_dir_all(&folder).unwrap();
        h.set_size(vec2(1600.0, 1000.0));
        h.run();
        h.render().unwrap().save(Path::new(&folder).join("iw2-wall-face-3d.png")).unwrap();
    }

    // Delete removes a picked point and its incident line. With nothing picked the wall stays selected.
    key(&mut h, Key::Delete);
    assert!(face_shape(&h, id, face).unwrap().lines.is_empty());
    assert!(!face_shape(&h, id, face).unwrap().points.iter().any(|p| p.id == identity));
    key(&mut h, Key::Delete);
    assert_eq!(h.state().selection, [id]);
    press(&mut h, "Reset Shape");
    assert!(h.state().session.model.wall(id).unwrap().shape.is_empty());
    assert_eq!(h.state().selection, [id]);
}

#[test]
fn wall_face_shape_type_properties_can_choose_which_layer_absorbs_its_change() {
    let mut h = wide(WALL);
    let id = ids(&h, "wall")[0];
    click(&mut h, P2(3000.0, 0.0));
    press(&mut h, "Edit Type");
    let first = h.get_all_by_role_and_label(Role::CheckBox, "Variable").next().expect("the finish layer's variable option");
    first.scroll_to_me();
    h.run();
    h.get_all_by_role_and_label(Role::CheckBox, "Variable").next().unwrap().click();
    h.run();
    press(&mut h, "OK");
    let layers = h.state().session.model.type_layers("wall", "Historic");
    assert!(layers[0].variable && !layers[1].variable);
    assert_eq!(variable_layer(layers), 0);
    let done = h.state_mut().run("add_wall_face_point", json!({"id":id,"face":"exterior","at":[3000,1600],"z":60}));
    assert!(done.is_some());
    h.run();
    h.get_by_label("Variable Layer").scroll_to_me();
    h.run();
    assert!(painted(&h).iter().any(|t| t.starts_with("Finish ·")));
}

#[test]
fn a_wall_face_can_be_fitted_to_a_placed_cloud_from_shape_editing() {
    let dir = std::env::temp_dir().join(format!("bimcraft-ui-wall-fit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("survey.xyz");
    let points: String = (1..=59)
        .flat_map(|u| {
            let x = f64::from(u) * 100.0;
            (1..=31).map(move |v| {
                let z = f64::from(v) * 100.0;
                let bulge = 140.0 * (x * std::f64::consts::PI / 6000.0).sin() * (z * std::f64::consts::PI / 3200.0).sin();
                format!("{x} {} {z}\n", 150.0 + bulge)
            })
        })
        .collect();
    std::fs::write(&path, points).unwrap();
    let mut h = app(&format!(
        "{WALL}\npoint_cloud {}\npoint_cloud {}",
        json!({"path": path, "name": "Masonry Survey", "origin": "file", "units": "mm"}),
        json!({"cloud": "Masonry Survey", "at": [3000, -1800]})
    ));
    std::fs::remove_dir_all(dir).unwrap();
    let wall = ids(&h, "wall")[0];
    let clouds = ids(&h, "pointcloud");
    assert_eq!(clouds.len(), 2);
    click(&mut h, P2(3000.0, 0.0));
    assert_eq!(h.state().selection, [wall]);
    let before_camera = if std::env::var_os("BIMCRAFT_HBIM_DUMP").is_some() {
        let plan = h.state().sheet;
        h.set_size(vec2(1600.0, 1000.0));
        h.state_mut().set_tool(Tool::WallFaceShape(wall, Mode::Modify(Some(Pick { face: Face::Exterior, sub: None }))));
        h.hover_at(Pos2::ZERO);
        h.run();
        look_at_wall(&mut h, 65.0);
        capture_grip(&mut h, "iw4-wall-face-before-fit.png");
        let camera = h.state().orbit.camera.unwrap();
        h.state_mut().open_sheet(plan);
        h.state_mut().set_tool(Tool::Modify);
        h.set_size(vec2(1280.0, 800.0));
        h.run();
        Some(camera)
    } else {
        None
    };
    press(&mut h, "Mode ▾");
    press(&mut h, "Fit Face to Point Cloud");
    let history = h.state().session.history().len();
    assert!(fit_apply_disabled(&h));
    choose(&mut h, "Face", "Interior Face");
    assert_eq!(combo_value(&h, "Face"), "Interior Face");
    choose(&mut h, "Face", "Exterior Face");

    let placed = format!("Masonry Survey · {}", clouds[0]);
    let duplicate = format!("Masonry Survey · {}", clouds[1]);
    choose(&mut h, "Point Cloud", &duplicate);
    press_near(&mut h, "Preview", "Search Distance");
    assert!(fit_apply_disabled(&h));
    choose(&mut h, "Point Cloud", &placed);
    press_near(&mut h, "Preview", "Search Distance");
    let text = painted(&h);
    assert!(text.iter().any(|s| s.starts_with("Coverage: ")), "{text:?}");
    assert!(text.iter().any(|s| s.starts_with("Matched points: ")));
    assert!(text.iter().any(|s| s.starts_with("Deviation: RMS ")));
    assert!(!fit_apply_disabled(&h));
    assert!(wall_face(&h, wall, Face::Exterior).is_none());
    assert_eq!(h.state().session.history().len(), history);
    capture_grip(&mut h, "iw4-wall-face-fit-preview.png");

    type_into(&mut h, "Search Distance", "225");
    assert!(fit_apply_disabled(&h));
    press_near(&mut h, "Preview", "Search Distance");
    press_near(&mut h, "Apply", "Search Distance");
    assert_eq!(h.state().sheet, Sheet::View3D);
    assert_eq!(h.state().selection, [wall]);
    assert!(wall_face(&h, wall, Face::Interior).is_none());
    let fitted = wall_face(&h, wall, Face::Exterior).expect("the fitted wall face").clone();
    assert_eq!(h.state().session.history().len(), history + 1);
    if let Some(camera) = before_camera {
        h.set_size(vec2(1600.0, 1000.0));
        h.state_mut().orbit.camera = Some(camera);
        h.hover_at(Pos2::ZERO);
        h.run();
        capture_grip(&mut h, "iw4-wall-face-fitted.png");
    }

    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert!(wall_face(&h, wall, Face::Exterior).is_none());
    h.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    h.run();
    assert_eq!(wall_face(&h, wall, Face::Exterior), Some(&fitted));

    press(&mut h, "Fit Face to Point Cloud");
    assert_eq!(combo_value(&h, "Face"), "Exterior Face");
    type_into(&mut h, "Spacing", "400");
    press_near(&mut h, "Preview", "Search Distance");
    press_near(&mut h, "Apply", "Search Distance");
    assert!(face_shape(&h, wall, Face::Exterior).unwrap().points.len() > fitted.points().unwrap().points.len());
    assert_eq!(h.state().session.history().len(), history + 2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(wall_face(&h, wall, Face::Exterior), Some(&fitted));

    press(&mut h, "Interior Face");
    press(&mut h, "Fit Face to Point Cloud");
    assert_eq!(combo_value(&h, "Face"), "Interior Face");
    key(&mut h, Key::Escape);
    assert!(h.query_by_role_and_label(Role::TextInput, "Search Distance").is_none());
    assert_eq!(h.state().tool, Tool::WallFaceShape(wall, Mode::Modify(Some(Pick { face: Face::Interior, sub: None }))));
    assert_eq!(h.state().session.history().len(), history + 1);
}
