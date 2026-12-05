//! Wall face shaping through the contextual tools in the project desktop.

use super::*;
use bimcraft_core::model::Shape;
use bimcraft_core::walls::shape::{Face, FaceShape, face_point, variable_layer};
use std::path::Path;

const WALL: &str = r#"type {"category":"wall","name":"Historic","layers":[{"function":"finish","thickness":30},{"function":"structure","thickness":270}]}
wall {"points":[[0,0],[6000,0]],"type":"Historic","height":3200}"#;

fn face_shape<'a>(h: &'a Harness<'_, BimApp>, id: Id, face: Face) -> Option<&'a Shape> {
    match h.state().session.model.wall(id)?.shape.face(face) {
        Some(FaceShape::Points(s)) => Some(s),
        _ => None,
    }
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
