//! Survey areas picked, drawn and edited through the desktop.
use super::*;
use bimcraft_core::face::FaceId;
use bimcraft_core::survey_area::{SurveyArea, SurveyKind};

pub(super) const WALL: &str = r#"wall {"points": [[0, 0], [6000, 0]], "height": 3000}"#;

pub(super) fn point(h: &Harness<BimApp>, uv: P2) -> Pos2 {
    let a = h.state();
    let m = &a.session.model;
    let host = ids(h, "wall")[0];
    let face = match a.sketch.as_ref().map(|sk| sk.of) {
        Some(crate::sketch::Of::Survey { face, .. } | crate::sketch::Of::FaceLinework { face, .. }) => face,
        _ => FaceId::Exterior,
    };
    let p = m.face_chart(m.guid(host), face).unwrap().point(uv);
    match a.sheet {
        Sheet::Section(view) => {
            let (cam, _) = bimcraft_core::render::section_camera(m, view, a.canvas.view(view).unwrap()).unwrap();
            let (x, y, _) = cam.project(p);
            a.canvas.rect.min + vec2(x as f32, y as f32)
        }
        Sheet::View3D => a.screen3(p),
        _ => panic!("a view onto the wall"),
    }
}

fn start(h: &mut Harness<BimApp>) {
    press(h, "Annotate");
    press(h, "Survey Area");
    let at = point(h, P2(2300.0, 1200.0));
    click_at(h, at);
    assert!(
        matches!(h.state().sketch.as_ref().map(|sk| sk.of), Some(crate::sketch::Of::Survey { .. })),
        "{:?} {:?}",
        h.state().tool,
        h.state().status
    );
}

fn rectangle(h: &mut Harness<BimApp>, x: f64, y: f64, size: f64) {
    for q in [P2(x, y), P2(x + size, y), P2(x + size, y + size), P2(x, y + size), P2(x, y)] {
        let at = point(h, q);
        click_at(h, at);
    }
}

fn area(h: &Harness<BimApp>) -> (Id, SurveyArea) {
    h.state()
        .session
        .model
        .elements
        .iter()
        .find_map(|(id, e)| match e {
            Element::SurveyArea(area) => Some((*id, area.clone())),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no area: {:?}", h.state().status))
}

pub(super) fn picture(h: &mut Harness<BimApp>, name: &str) {
    let Some(folder) = std::env::var_os("BIMCRAFT_SURVEY_DUMP") else { return };
    let folder = std::path::Path::new(&folder);
    std::fs::create_dir_all(folder).unwrap();
    for (look, theme, light) in [
        ("light", egui::ThemePreference::Light, false),
        ("dark", egui::ThemePreference::Dark, false),
        ("paper", egui::ThemePreference::Dark, true),
    ] {
        h.ctx.set_theme(theme);
        h.state_mut().light_canvas = light;
        h.run();
        h.render().unwrap().save(folder.join(format!("{name}-{look}.png"))).unwrap();
    }
}

#[test]
fn returning_to_a_plan_ends_the_survey_face_picker() {
    let mut h = wide(WALL);
    let plan = h.state().sheet;
    press(&mut h, "Annotate");
    press(&mut h, "Survey Area");
    assert_eq!(h.state().sheet, Sheet::View3D);
    assert_eq!(h.state().tool, Tool::SurveyArea);
    h.state_mut().open_sheet(plan);
    h.run();
    assert_eq!(h.state().tool, Tool::Modify);
}

#[test]
fn section_box_selects_boundary_lines_and_cancel_preserves_the_area() {
    let mut h = wide(WALL);
    let view = h.state_mut().session.execute("section", &json!({"start":[7000,1000],"end":[-1000,1000]})).unwrap()["id"].as_u64().unwrap();
    h.state_mut().open_sheet(Sheet::Section(view));
    h.run();
    start(&mut h);
    rectangle(&mut h, 1000.0, 500.0, 1800.0);
    assert_eq!(h.state().sketch.as_ref().unwrap().lines.len(), 4);
    press(&mut h, "Finish Edit Mode");
    let made = area(&h);
    h.get_by_label("Edit Boundary").scroll_to_me();
    h.run();
    press(&mut h, "Edit Boundary");
    assert!(h.state().sketch.is_some(), "Edit Boundary: {:?}", h.state().status);
    let a = point(&h, P2(700.0, 200.0));
    let b = point(&h, P2(3100.0, 800.0));
    // Left to right selects the one fully enclosed line, whichever way the view faces.
    let (a, b) = if a.x < b.x { (a, b) } else { (b, a) };
    drag_screen(&mut h, a, b, PointerButton::Primary);
    assert_eq!(h.state().sketch.as_ref().unwrap().picked.len(), 1);
    key(&mut h, Key::Delete);
    assert_eq!(h.state().sketch.as_ref().unwrap().lines.len(), 3);
    press(&mut h, "Cancel Edit Mode");
    assert_eq!(area(&h), made);
    assert_eq!(h.state().selection, [made.0]);
}

#[test]
fn crack_draw_edit_and_measure_in_elevation() {
    let mut h = wide(WALL);
    let host = ids(&h, "wall")[0];
    let view = h.state_mut().session.execute("elevation", &json!({"on":host,"at":[3000,-3000]})).unwrap()["id"].as_u64().unwrap();
    h.state_mut().open_sheet(Sheet::Section(view));
    h.run();
    start(&mut h);
    press(&mut h, "Crack");
    for q in [P2(1000., 500.), P2(2300., 500.), P2(2300., 1900.)] {
        let at = point(&h, q);
        click_at(&mut h, at);
    }
    press(&mut h, "Finish Edit Mode");
    let (id, made) = area(&h);
    assert!(matches!(made.kind, SurveyKind::Crack(_)));
    assert_eq!(made.outline.len(), 3);
    let guid = h.state().session.model.guid(id);
    for (label, value) in
        [("Crack Width", "0.25"), ("Crack Direction", "stepped"), ("Crack Evolution", "stable"), ("Observed On", "2026-04-15")]
    {
        type_into(&mut h, label, value);
        key(&mut h, Key::Enter);
    }
    let (_, current) = area(&h);
    let SurveyKind::Crack(ref crack) = current.kind else { panic!() };
    assert_eq!(crack.width_mm, Some(0.25));
    assert_eq!(crack.direction.as_deref(), Some("stepped"));
    assert_eq!(crack.evolution.as_deref(), Some("stable"));
    assert_eq!(crack.observed_on.as_deref(), Some("2026-04-15"));
    let legend = h.state_mut().session.execute("colour_fill", &json!({"view":view,"by":"Crack Direction","legend":true})).unwrap();
    assert_eq!(legend["count"], 1);
    assert_eq!(legend["rows"][0]["value"], "stepped");
    h.run();
    press(&mut h, "Edit Boundary");
    assert_eq!(h.state().sketch.as_ref().unwrap().lines.len(), 2);
    press(&mut h, "Finish Edit Mode");
    assert_eq!(area(&h).1.kind, current.kind);
    assert_eq!(h.state().session.model.guid(id), guid);
    press(&mut h, "View");
    press(&mut h, "Schedules");
    press(&mut h, "Crack Patterns");
    assert!(matches!(h.state().sheet, Sheet::Table(_)));
    h.get_by_label("0.25 mm");
    h.get_by_label("stepped");
    h.get_by_label("stable");
    h.get_by_label("2026-04-15");
}

#[test]
fn elevation_outline_and_hole_are_one_undo_step() {
    let mut h = wide(WALL);
    let host = ids(&h, "wall")[0];
    let view = h.state_mut().session.execute("elevation", &json!({"on":host,"at":[3000,-3000]})).unwrap()["id"].as_u64().unwrap();
    h.state_mut().open_sheet(Sheet::Section(view));
    h.run();
    start(&mut h);
    let steps = h.state().session.history().len();
    rectangle(&mut h, 1000.0, 500.0, 2000.0);
    rectangle(&mut h, 1500.0, 1000.0, 750.0);
    picture(&mut h, "elevation-sketch");
    press(&mut h, "Finish Edit Mode");
    let (id, made) = area(&h);
    assert_eq!(made.host, h.state().session.model.guid(host));
    assert_eq!(made.face, FaceId::Interior);
    assert_eq!((made.outline.len(), made.holes.len(), made.holes[0].len()), (4, 1, 4));
    assert_eq!(h.state().selection, [id]);
    assert_eq!(h.state().session.history().len(), steps + 1);
    h.state_mut().session.execute("undo", &json!({})).unwrap();
    assert!(h.state().session.model.elements.get(id).is_none());
}

#[test]
fn draw_an_item_on_a_wall_in_3d_move_a_grip_and_delete_it() {
    let mut h = wide(WALL);
    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    let mut camera = h.state().orbit.camera.unwrap();
    (camera.azimuth, camera.elevation) = (70.0, 15.0);
    h.state_mut().orbit.camera = Some(camera);
    h.run();
    start(&mut h);
    type_into(&mut h, "Item Category", "Stone");
    key(&mut h, Key::Enter);
    rectangle(&mut h, 1000.0, 500.0, 1800.0);
    assert_eq!(h.state().sketch.as_ref().unwrap().lines.len(), 4);
    press(&mut h, "Finish Edit Mode");
    let (id, made) = area(&h);
    assert_eq!(made.kind, SurveyKind::Item("Stone".into()));
    picture(&mut h, "item-properties");
    let before_edit = h.state().session.history().len();
    h.get_by_label("Edit Boundary").scroll_to_me();
    h.run();
    press(&mut h, "Edit Boundary");
    assert!(h.state().sketch.is_some(), "Edit Boundary: {:?}", h.state().status);
    let start = point(&h, P2(1000.0, 500.0));
    let end = point(&h, P2(500.0, 800.0));
    drag_screen(&mut h, start, end, PointerButton::Primary);
    press(&mut h, "Finish Edit Mode");
    let (same, edited) = area(&h);
    assert_eq!(id, same);
    assert_eq!(edited.kind, made.kind);
    assert_eq!(h.state().session.history().len(), before_edit + 1);
    h.state_mut().session.execute("undo", &json!({})).unwrap();
    assert_eq!(area(&h), (id, made));
    h.state_mut().session.execute("redo", &json!({})).unwrap();
    assert_eq!(area(&h).1, edited);
    assert!(edited.outline.iter().any(|q| q.dist(P2(500.0, 800.0)) < 1.0), "{:?}", edited.outline);
    key(&mut h, Key::Delete);
    assert!(h.state().session.model.elements.get(id).is_none());
}

#[test]
fn dragging_a_round_column_grip_keeps_its_turn_in_the_face_coordinates() {
    let mut h = wide(r#"column {"type": "Round 300", "at": [0, 0], "height": 2500}"#);
    let host = ids(&h, "column")[0];
    let face = FaceId::Side(0);
    let made = h
        .state_mut()
        .session
        .execute("survey_area", &json!({"host": host, "face": face, "outline": [[100, 900], [700, 900], [700, 1700], [100, 1700]]}))
        .unwrap();
    let id = made["id"].as_u64().unwrap();
    let model = &h.state().session.model;
    let chart = model.face_chart(model.guid(host), face).unwrap();
    let from = P2(700.0, 900.0);
    let to = P2(700.0, 1120.0);

    // Let the view fit first, then look squarely at the grip on the far end of the outline in chart coordinates.
    h.state_mut().open_sheet(Sheet::View3D);
    h.state_mut().selection = vec![id];
    h.run();
    let mut camera = h.state().orbit.camera.unwrap();
    let [x, y, _] = chart.normal(from);
    (camera.azimuth, camera.elevation, camera.scale) = (y.atan2(x).to_degrees(), 0.0, 0.4);
    camera.target = chart.point((from + to) * 0.5);
    h.state_mut().orbit.camera = Some(camera);
    h.run();
    h.get_by_label("Edit Boundary").scroll_to_me();
    h.run();
    press(&mut h, "Edit Boundary");
    assert!(h.state().sketch.is_some(), "Edit Boundary: {:?}", h.state().status);

    let start = h.state().screen3(chart.point(from));
    let end = h.state().screen3(chart.point(to));
    drag_screen(&mut h, start, end, PointerButton::Primary);
    press(&mut h, "Finish Edit Mode");
    assert!(h.state().sketch.is_none(), "Finish Edit Mode: {:?}", h.state().status);
    let (edited_id, edited) = area(&h);
    assert_eq!(edited_id, id);
    assert!(edited.outline.iter().any(|q| q.dist(to) < 1.0), "{:?}", edited.outline);
}
