//! Draw on a picked model face through the same desktop controls as survey boundaries.
use super::survey_sketch::{WALL, picture, point};
use super::*;
use bimcraft_core::curves::Curve;
use bimcraft_core::face_linework::FaceLinework;
use bimcraft_core::graphics::Detail;

mod dxf;
mod stone_perf;

fn start(h: &mut Harness<BimApp>) {
    press(h, "Annotate");
    press(h, "Face Linework");
    on_wall(h, P2(2300.0, 1200.0));
    assert!(
        matches!(h.state().sketch.as_ref().map(|sk| sk.of), Some(crate::sketch::Of::FaceLinework { .. })),
        "{:?} {:?}",
        h.state().tool,
        h.state().status
    );
}

fn on_wall(h: &mut Harness<BimApp>, uv: P2) {
    let at = point(h, uv);
    click_at(h, at);
}

fn selected(h: &Harness<BimApp>) -> (Id, FaceLinework) {
    let app = h.state();
    let &[id] = app.selection.as_slice() else { panic!("no drawing selected, {:?}", app.status) };
    let Some(Element::FaceLinework(a)) = app.session.model.elements.get(id) else { panic!("selection {id}") };
    (id, a.clone())
}

fn edit(h: &mut Harness<BimApp>) {
    h.get_by_label("Edit Sketch").scroll_to_me();
    h.run();
    press(h, "Edit Sketch");
    assert!(h.state().sketch.is_some(), "{:?}", h.state().status);
}

#[test]
fn annotate_keeps_region_and_tag_tools_in_view_at_1280() {
    let mut h = app(WALL);
    press(&mut h, "Annotate");
    let window = h.ctx.content_rect();
    for tool in ["Filled Region", "Masking Region", "Survey Area", "Face Linework", "Text", "Measure", "Tag by Category", "Tag All"] {
        assert!(h.get_all_by_label(tool).any(|node| window.contains_rect(node.rect())), "{tool} is missing or clipped");
    }
    picture(&mut h, "linework-annotate-1280");
}

#[test]
fn open_arc_in_elevation_survives_edit_and_cancel() {
    let mut h = wide(WALL);
    let host = ids(&h, "wall")[0];
    let view = h.state_mut().session.execute("elevation", &json!({"on":host,"at":[3000,-3000]})).unwrap()["id"].as_u64().unwrap();
    h.state_mut().open_sheet(Sheet::Section(view));
    h.run();
    start(&mut h);
    let steps = h.state().session.history().len();
    choose(&mut h, "Line Style", "Wide Lines");
    choose(&mut h, "Minimum Detail Level", "Medium");
    press(&mut h, "Start-End-Radius Arc");
    for q in [P2(800.0, 800.0), P2(3200.0, 800.0), P2(2000.0, 2000.0)] {
        on_wall(&mut h, q);
    }
    assert_eq!(h.state().sketch.as_ref().unwrap().lines.len(), 1);
    choose(&mut h, "Fill Pattern", "Diagonal Up");
    press(&mut h, "Finish Edit Mode");
    assert!(h.state().sketch.is_some() && h.state().status.error);
    assert_eq!(h.state().session.history().len(), steps);
    choose(&mut h, "Fill Pattern", "None");
    press(&mut h, "Finish Edit Mode");
    let (id, a) = selected(&h);
    assert_eq!(a.host, h.state().session.model.guid(host));
    assert_eq!(a.detail, Detail::Medium);
    assert_eq!(a.style, "Wide Lines");
    assert_eq!(a.fill, None);
    assert!(matches!(&a.curves[..], [Curve::Poly { arcs, .. }] if !arcs.is_empty()));
    assert_eq!(h.state().session.history().len(), steps + 1);
    edit(&mut h);
    assert_eq!(h.state().sketch.as_ref().unwrap().lines[0].curve, a.curves[0]);
    choose(&mut h, "Minimum Detail Level", "Fine");
    key(&mut h, Key::Delete);
    press(&mut h, "Cancel Edit Mode");
    assert_eq!(selected(&h), (id, a));
    assert_eq!(h.state().session.history().len(), steps + 1);
}

#[test]
fn fill_in_3d_move_a_grip_keep_the_style_and_delete() {
    let mut h = wide(WALL);
    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    let mut camera = h.state().orbit.camera.unwrap();
    (camera.azimuth, camera.elevation) = (70.0, 15.0);
    h.state_mut().orbit.camera = Some(camera);
    h.run();
    start(&mut h);
    choose(&mut h, "Line Style", "Wide Lines");
    choose(&mut h, "Fill Pattern", "Diagonal Up");
    for q in [P2(1000.0, 500.0), P2(3600.0, 500.0), P2(3600.0, 2300.0), P2(1000.0, 2300.0), P2(1000.0, 500.0)] {
        on_wall(&mut h, q);
    }
    picture(&mut h, "linework-sketch");
    press(&mut h, "Finish Edit Mode");
    let (id, made) = selected(&h);
    assert_eq!(made.curves.len(), 4);
    assert_eq!(made.detail, Detail::Coarse);
    assert_eq!(made.fill.as_deref(), Some("Diagonal Up"));
    picture(&mut h, "linework-properties");
    let steps = h.state().session.history().len();
    edit(&mut h);
    let start = point(&h, P2(1000.0, 500.0));
    let end = point(&h, P2(500.0, 800.0));
    drag_screen(&mut h, start, end, PointerButton::Primary);
    press(&mut h, "Finish Edit Mode");
    let (same, edited) = selected(&h);
    assert_eq!(same, id);
    assert_eq!(edited.style, "Wide Lines");
    assert_eq!(edited.fill, made.fill);
    assert!(edited.curves.iter().any(|c| c.start().dist(P2(500.0, 800.0)) < 1.0), "{:?}", edited.curves);
    assert_eq!(h.state().session.history().len(), steps + 1);
    h.state_mut().session.execute("undo", &json!({})).unwrap();
    assert_eq!(selected(&h), (id, made));
    h.state_mut().session.execute("redo", &json!({})).unwrap();
    assert_eq!(selected(&h), (id, edited));
    key(&mut h, Key::Delete);
    assert!(h.state().session.model.elements.get(id).is_none());
    assert_eq!(ids(&h, "wall").len(), 1);
}

#[test]
fn tools_palette_opens_the_face_picker_from_a_plan() {
    let mut h = bimcraft(WALL);
    let plan = h.state().sheet;
    h.get_by_label("Annotate").scroll_to_me();
    h.run();
    press(&mut h, "Annotate");
    h.get_by_label("Face Linework").scroll_to_me();
    h.run();
    press(&mut h, "Face Linework");
    assert_eq!(h.state().sheet, Sheet::View3D);
    assert_eq!(h.state().tool, Tool::FaceLinework);
    let mut camera = h.state().orbit.camera.unwrap();
    (camera.azimuth, camera.elevation) = (70.0, 15.0);
    h.state_mut().orbit.camera = Some(camera);
    h.run();
    on_wall(&mut h, P2(2300.0, 1200.0));
    on_wall(&mut h, P2(1000.0, 500.0));
    on_wall(&mut h, P2(3300.0, 1700.0));
    picture(&mut h, "linework-tools");
    h.get_by_label("Finish Edit Mode").scroll_to_me();
    h.run();
    press(&mut h, "Finish Edit Mode");
    let (id, made) = selected(&h);
    assert_eq!(made.curves.len(), 1);
    assert_eq!(made.fill, None);
    assert_eq!(made.style, "Thin Lines");
    picture(&mut h, "linework-inspector");
    h.state_mut().open_sheet(plan);
    h.run();
    assert_eq!(h.state().tool, Tool::Modify);
    h.state_mut().selection = vec![id];
    h.run();
    edit(&mut h);
    assert_eq!(h.state().sheet, Sheet::View3D);
    assert_eq!(h.state().sketch.as_ref().unwrap().picked.len(), 1);
}

#[test]
fn arc_wall_sketch_uses_face_millimetres_and_saves_the_anchor_at_its_wall_station() {
    let mut h = wide(
        r#"wall {"points":[[0,0],[4000,0]],"arc":180,"height":3000}
face_linework {"host":100002,"face":"exterior","style":"Wide Lines","curves":[{"centre":[3000,1500],"radius":450}]}"#,
    );
    let id = ids(&h, "facelinework")[0];
    h.state_mut().selection = vec![id];
    h.run();
    edit(&mut h);
    let sketch = h.state().sketch.as_ref().unwrap();
    let Curve::Circle { centre, radius } = sketch.lines[0].curve else { panic!("circle") };
    assert!(centre.dist(P2(2850.0, 1500.0)) < 1e-5);
    assert_eq!(radius, 450.0);
    h.state_mut().sketch.as_mut().unwrap().lines[0].curve = Curve::Circle { centre: centre + P2(190.0, 0.0), radius };
    h.run();
    press(&mut h, "Finish Edit Mode");
    let (same, a) = selected(&h);
    assert_eq!(same, id);
    let Curve::Circle { centre, radius } = a.curves[0] else { panic!("circle") };
    assert!(centre.dist(P2(3200.0, 1500.0)) < 1e-5);
    assert_eq!(radius, 450.0);
}
