//! Curved face picking, drawing and editing through the native flat view.

use super::survey_sketch::picture;
use super::*;
use bimcraft_core::face::{Chart, FaceId};
use bimcraft_core::graphics::Look;
use bimcraft_core::unrolled::{developed_uv, stored_uv, width};

const ARC_WALL: &str = r#"wall {"points":[[0,0],[6800,0]],"arc":90,"height":3900}"#;

fn enter_from_3d(h: &mut Harness<BimApp>, id: Id, face: FaceId, aim: P2) -> Chart {
    let host = gid(h, id);
    let chart = h.state().session.model.face_chart(host, face).unwrap();
    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    let mut camera = h.state().orbit.camera.unwrap();
    let [x, y, _] = chart.normal(aim);
    camera.azimuth = y.atan2(x).to_degrees();
    camera.elevation = 0.0;
    camera.target = chart.point(aim);
    camera.lens = None;
    h.state_mut().orbit.camera = Some(camera);
    h.state_mut().set_tool(Tool::Unroll);
    h.run();
    let at = h.state().screen3(chart.point(aim));
    click_at(h, at);
    assert_eq!(h.state().sheet, Sheet::Unrolled, "{:?}", h.state().status);
    assert_eq!(h.state().unrolled_face(), Some((host, face)));
    chart
}

fn screen(h: &Harness<BimApp>, uv: P2) -> Pos2 {
    let app = h.state();
    let (host, face) = app.unrolled_face().unwrap();
    let chart = app.session.model.face_chart(host, face).unwrap();
    let (x, y) = app.canvas.view(0).expect("the unrolled camera").px(bimcraft_core::unrolled::Facing::of(&chart).map(uv));
    let at = app.view_rect.min + vec2(x, y);
    assert!(app.view_rect.contains(at), "{uv:?} maps outside the canvas to {at:?}");
    at
}

fn draw(h: &mut Harness<BimApp>, points: &[P2]) {
    for &point in points {
        let at = screen(h, point);
        click_at(h, at);
    }
}

fn finish(h: &mut Harness<BimApp>) -> Id {
    h.get_by_label("Finish Edit Mode").scroll_to_me();
    h.run();
    press(h, "Finish Edit Mode");
    assert!(h.state().sketch.is_none(), "{:?}", h.state().status);
    assert_eq!(h.state().sheet, Sheet::Unrolled);
    let &[id] = h.state().selection.as_slice() else { panic!("the finished sketch should be selected") };
    id
}

fn edit(h: &mut Harness<BimApp>, label: &str) {
    h.get_by_label(label).scroll_to_me();
    h.run();
    press(h, label);
    assert!(h.state().sketch.is_some(), "{:?}", h.state().status);
    assert_eq!(h.state().sheet, Sheet::Unrolled);
}

fn move_grip(h: &mut Harness<BimApp>, from: P2, to: P2) {
    let a = screen(h, from);
    let b = screen(h, to);
    drag_screen(h, a, b, PointerButton::Primary);
}

fn near(got: P2, expected: P2) {
    assert!(got.dist(expected) < 1.0, "{got:?} expected near {expected:?}");
}

#[test]
fn unrolled_pick_prefers_a_stroke_and_cycles_over_the_fill_and_host() {
    let mut h = app(ARC_WALL);
    let host = ids(&h, "wall")[0];
    let face = FaceId::Exterior;
    h.state_mut().session.execute("type", &json!({"category":"door","name":"Opening","width":1000,"height":2100})).unwrap();
    let mut add = |command, params| h.state_mut().session.execute(command, &params).unwrap()["id"].as_u64().unwrap();
    add("door", json!({"wall":host,"offset":3000,"type":"Opening"}));
    let line = add(
        "face_linework",
        json!({"host":host,"face":"exterior","style":"Thin Lines",
        "curves":[{"start":[1000,1500],"end":[3500,1500]}]}),
    );
    let area = add(
        "survey_area",
        json!({"host":host,"face":"exterior",
        "outline":[[500,500],[4000,500],[4000,2500],[500,2500]]}),
    );
    let chart = h.state().session.model.face_chart(gid(&h, host), face).unwrap();
    h.state_mut().open_unrolled(host, face);
    h.run();
    let overlap = developed_uv(&chart, P2(2495.0, 1500.0));
    draw(&mut h, &[overlap]);
    assert_eq!(h.state().selection, [line]);
    key(&mut h, Key::Tab);
    draw(&mut h, &[overlap]);
    assert_eq!(h.state().selection, [area]);
    key(&mut h, Key::Tab);
    draw(&mut h, &[overlap]);
    assert_eq!(h.state().selection, [host]);

    draw(&mut h, &[developed_uv(&chart, P2(2495.0, 900.0))]);
    assert_eq!(h.state().selection, [area]);
    key(&mut h, Key::Delete);
    assert!(h.state().session.model.elements.get(area).is_none());
    assert!(h.state().session.model.wall(host).is_some());
}

#[test]
fn unrolled_arc_linework_edits_in_developed_mm_and_refreshes_the_3d_face() {
    let mut h = app(ARC_WALL);
    let host = ids(&h, "wall")[0];
    let chart = enter_from_3d(&mut h, host, FaceId::Exterior, P2(3500.0, 2450.0));
    assert!((chart.station_scale() - 1.0).abs() > 0.01);

    h.state_mut().set_tool(Tool::FaceLinework);
    h.run();
    let a = P2(1500.0, 1100.0);
    let b = P2(4750.0, 2200.0);
    draw(&mut h, &[a, b]);
    let id = finish(&mut h);
    let endpoints = |h: &Harness<BimApp>| {
        let Some(Element::FaceLinework(linework)) = h.state().session.model.elements.get(id) else { panic!("face linework") };
        assert_eq!((linework.host, linework.face), (chart.element, chart.face));
        let [curve] = linework.curves.as_slice() else { panic!("one stroke") };
        [curve.start(), curve.end()]
    };
    near(endpoints(&h)[0], stored_uv(&chart, a));
    near(endpoints(&h)[1], stored_uv(&chart, b));

    edit(&mut h, "Edit Sketch");
    let sk = h.state().sketch.as_ref().unwrap();
    near(sk.lines[0].curve.start(), a);
    let moved = P2(1800.0, 1650.0);
    move_grip(&mut h, a, moved);
    assert_eq!(finish(&mut h), id);
    near(endpoints(&h)[0], stored_uv(&chart, moved));
    near(endpoints(&h)[1], stored_uv(&chart, b));

    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    let app = h.state();
    let (model, scene) = app.orbit.scene.as_ref().expect("the rebuilt 3D scene");
    assert!(Arc::ptr_eq(model, &app.session.model));
    let look = Look::of_3d_view(model, app.active_3d());
    let mesh = bimcraft_core::view3d::gpu::Mesh::new(scene, &look).unwrap();
    let ink = &mesh.vertices[mesh.ink_from..mesh.clear_from];
    assert!(!ink.is_empty(), "the edited mark has no 3D ink");
    for vertex in ink {
        let world = std::array::from_fn(|i| mesh.origin[i] + f64::from(vertex.position[i]));
        let raw = chart.uv(world);
        let uv = developed_uv(&chart, raw);
        assert!(bimcraft_core::geom::dist_to_segment(uv, moved, b) < 30.0, "stale or misplaced 3D ink at {uv:?}");
        let on_face = chart.point(raw);
        let normal = chart.normal(raw);
        let lift = (0..3).map(|i| (world[i] - on_face[i]) * normal[i]).sum::<f64>();
        assert!((1.0..3.0).contains(&lift), "ink is {lift} mm from the curved face");
    }
}

fn survey_edit(h: &mut Harness<BimApp>, chart: &Chart, corners: [P2; 4], moved: P2) {
    h.state_mut().set_tool(Tool::SurveyArea);
    h.run();
    draw(h, &[corners[0], corners[1], corners[2], corners[3], corners[0]]);
    let id = finish(h);
    let outline = |h: &Harness<BimApp>| {
        let Some(Element::SurveyArea(area)) = h.state().session.model.elements.get(id) else { panic!("survey area") };
        assert_eq!((area.host, area.face), (chart.element, chart.face));
        area.outline.clone()
    };
    let contains = |ring: &[P2], q| {
        let expected = stored_uv(chart, q);
        assert!(ring.iter().any(|p| p.dist(expected) < 1.0), "expected {expected:?} in {ring:?}");
    };
    let initial = outline(h);
    assert_eq!(initial.len(), 4);
    for q in corners {
        contains(&initial, q);
    }
    edit(h, "Edit Boundary");
    let sk = h.state().sketch.as_ref().unwrap();
    assert!(sk.lines.iter().any(|line| line.curve.start().dist(corners[0]) < 1.0));
    move_grip(h, corners[0], moved);
    assert_eq!(finish(h), id);
    let edited = outline(h);
    assert_eq!(edited.len(), 4);
    contains(&edited, moved);
    for q in corners.into_iter().skip(1) {
        contains(&edited, q);
    }
}

#[test]
fn unrolled_arc_survey_boundary_returns_to_host_stations() {
    let mut h = app(ARC_WALL);
    let host = ids(&h, "wall")[0];
    let chart = enter_from_3d(&mut h, host, FaceId::Exterior, P2(3500.0, 2200.0));
    let corners = [P2(1900.0, 1100.0), P2(4700.0, 1100.0), P2(4700.0, 2750.0), P2(1900.0, 2750.0)];
    survey_edit(&mut h, &chart, corners, P2(2200.0, 1500.0));
}

#[test]
fn unrolled_round_column_edits_the_half_behind_the_original_camera() {
    let mut h = app(r#"column {"type":"Round 300","at":[0,0],"height":2500}"#);
    let host = ids(&h, "column")[0];
    let face = FaceId::Side(0);
    let chart = enter_from_3d(&mut h, host, face, P2(70.0, 1300.0));
    let period = width(&chart);
    let a = P2(480.0, 850.0);
    let [nx, ny, _] = chart.normal(P2(70.0, 1300.0));
    let [ax, ay, _] = chart.normal(a);
    assert!(period > 800.0 && ax * nx + ay * ny < 0.0);
    let corners = [a, P2(760.0, 850.0), P2(760.0, 1580.0), P2(480.0, 1580.0)];
    survey_edit(&mut h, &chart, corners, P2(600.0, 1080.0));
    picture(&mut h, "unrolled-round-column-1280");
}

#[test]
fn unrolled_round_column_draws_and_moves_a_short_stroke_across_the_seam() {
    let mut h = app(r#"column {"type":"Round 300","at":[0,0],"height":2500}"#);
    let host = ids(&h, "column")[0];
    let face = FaceId::Side(0);
    let chart = h.state().session.model.face_chart(gid(&h, host), face).unwrap();
    let period = width(&chart);
    let a = P2(840.0, 950.0);
    let b = P2(50.0, 950.0);
    h.state_mut().open_unrolled(host, face);
    h.run();
    h.state_mut().set_tool(Tool::FaceLinework);
    h.run();
    draw(&mut h, &[a, b]);
    let id = finish(&mut h);
    let endpoints = |h: &Harness<BimApp>| {
        let Some(Element::FaceLinework(mark)) = h.state().session.model.elements.get(id) else { panic!("face linework") };
        let [curve] = mark.curves.as_slice() else { panic!("one stroke") };
        [curve.start(), curve.end()]
    };
    near(endpoints(&h)[0], a);
    near(endpoints(&h)[1], b + P2(period, 0.0));

    let blank = P2(period * 0.5, 950.0);
    let wrapped = P2(25.0, 950.0);
    draw(&mut h, &[blank]);
    assert!(!h.state().selection.contains(&id));
    for point in [P2(period - 50.0, 950.0), wrapped] {
        draw(&mut h, &[point]);
        assert_eq!(h.state().selection, [id]);
    }
    edit(&mut h, "Edit Sketch");
    draw(&mut h, &[blank]);
    assert!(h.state().sketch.as_ref().unwrap().picked.is_empty());
    draw(&mut h, &[wrapped]);
    assert!(h.state().sketch.as_ref().unwrap().picked.contains(&0));

    let moved = P2(890.0, 1100.0);
    move_grip(&mut h, b, moved);
    assert_eq!(finish(&mut h), id);
    near(endpoints(&h)[0], a);
    near(endpoints(&h)[1], moved);
}

#[test]
fn unrolled_seam_linework_can_be_picked_and_snapped_on_the_wrapped_side() {
    let mut h = app(r#"column {"type":"Round 300","at":[0,0],"height":2500}"#);
    let host = ids(&h, "column")[0];
    let face = FaceId::Side(0);
    let chart = h.state().session.model.face_chart(gid(&h, host), face).unwrap();
    let period = width(&chart);
    let a = P2(period - 140.0, 950.0);
    let b = P2(period + 120.0, 950.0);
    let end = P2(230.0, 1320.0);
    let id = h
        .state_mut()
        .session
        .execute(
            "face_linework",
            &json!({"host":host,"face":face,"style":"Thin Lines",
        "curves":[{"start":a,"end":b}]}),
        )
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    h.state_mut()
        .session
        .execute(
            "face_linework",
            &json!({"host":host,"face":face,"style":"Thin Lines",
        "curves":[{"start":end,"end":[410,1320]}]}),
        )
        .unwrap();
    h.state_mut().open_unrolled(host, face);
    h.run();
    draw(&mut h, &[P2(60.0, 950.0)]);
    assert_eq!(h.state().selection, [id]);
    edit(&mut h, "Edit Sketch");

    draw(&mut h, &[P2(480.0, 1900.0)]);
    assert!(h.state().sketch.as_ref().unwrap().picked.is_empty());
    draw(&mut h, &[P2(60.0, 950.0)]);
    assert!(h.state().sketch.as_ref().unwrap().picked.contains(&0));
    move_grip(&mut h, P2(120.0, 950.0), end + P2(10.0, 10.0));
    assert_eq!(finish(&mut h), id);
    let Some(Element::FaceLinework(mark)) = h.state().session.model.elements.get(id) else { panic!("face linework") };
    near(mark.curves[0].start(), a);
    near(mark.curves[0].end(), end + P2(period, 0.0));
}

#[test]
fn unrolled_seam_survey_grip_stays_on_its_original_turn() {
    let mut h = app(r#"column {"type":"Round 300","at":[0,0],"height":2500}"#);
    let host = ids(&h, "column")[0];
    let face = FaceId::Side(0);
    let chart = h.state().session.model.face_chart(gid(&h, host), face).unwrap();
    let period = width(&chart);
    let id = h
        .state_mut()
        .session
        .execute(
            "survey_area",
            &json!({"host":host,"face":face,
        "outline":[[-210,700],[170,700],[170,1500],[-210,1500]]}),
        )
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    h.state_mut().open_unrolled(host, face);
    h.run();
    draw(&mut h, &[P2(period - 90.0, 1040.0)]);
    assert_eq!(h.state().selection, [id]);
    edit(&mut h, "Edit Boundary");

    let target = P2(630.0, 1000.0);
    let moved = target - P2(period, 0.0);
    move_grip(&mut h, P2(period - 210.0, 700.0), target);
    assert_eq!(finish(&mut h), id);
    let Some(Element::SurveyArea(area)) = h.state().session.model.elements.get(id) else { panic!("survey area") };
    assert!(area.outline.iter().any(|q| q.dist(moved) < 1.0), "{:?}", area.outline);
    assert!(area.outline.iter().any(|q| q.dist(P2(170.0, 1500.0)) < 1.0), "{:?}", area.outline);
}

#[test]
fn unrolled_view_stays_open_until_its_sketch_is_finished_or_canceled() {
    let mut h = app(ARC_WALL);
    let host = ids(&h, "wall")[0];
    h.state_mut().open_unrolled(host, FaceId::Exterior);
    h.run();
    h.state_mut().set_tool(Tool::FaceLinework);
    h.run();
    draw(&mut h, &[P2(1700.0, 1000.0), P2(3200.0, 1600.0)]);
    h.state_mut().close_view(Sheet::Unrolled);
    assert_eq!(h.state().sheet, Sheet::Unrolled);
    assert_eq!(h.state().sketch.as_ref().unwrap().lines.len(), 1);
    assert!(h.state().status.error);
    h.state_mut().cancel_sketch();
    h.state_mut().close_view(Sheet::Unrolled);
    assert!(h.state().unrolled.is_none());
    assert!(!h.state().views.contains(&Sheet::Unrolled));
}

#[test]
fn unrolled_view_closes_if_the_host_straightens_during_a_sketch() {
    let mut h = app(ARC_WALL);
    let host = ids(&h, "wall")[0];
    h.state_mut().open_unrolled(host, FaceId::Exterior);
    h.run();
    h.state_mut().set_tool(Tool::FaceLinework);
    h.run();
    assert!(h.state().sketch.is_some());
    h.state_mut().session.execute("modify", &json!({"id":host, "arc":0})).unwrap();
    h.run();
    assert!(h.state().session.model.elements.get(host).is_some());
    assert!(h.state().sketch.is_none());
    assert!(h.state().unrolled.is_none());
    assert!(!h.state().views.contains(&Sheet::Unrolled));
    assert_ne!(h.state().sheet, Sheet::Unrolled);
}

#[test]
fn unrolled_masonry_elevation_screenshot_at_1280() {
    let mut h = app(ARC_WALL);
    let host = ids(&h, "wall")[0];
    let face = FaceId::Exterior;
    let s = &mut h.state_mut().session;
    s.execute("type", &json!({"category":"window","name":"Survey Window","width":1500,"height":1450,"sill":1450})).unwrap();
    s.execute("window", &json!({"wall":host,"offset":4020,"type":"Survey Window"})).unwrap();
    let chart = s.model.face_chart(s.model.guid(host), face).unwrap();
    assert_eq!(chart.openings.len(), 1);
    let mut joints = Vec::new();
    for (row, [base, rise]) in
        [[290, 420], [710, 320], [1030, 460], [1490, 360], [1850, 485], [2335, 345], [2680, 435], [3115, 420]].into_iter().enumerate()
    {
        let mut x = 170;
        let steps = [640, 450, 830, 710, 545, 760, 580];
        let mut i = row * 2;
        while x < 7220 {
            let end = (x + steps[i % steps.len()]).min(7220);
            if end - x > 50 {
                joints.push(json!({
                    "points": [[x, base + 7], [end - 13, base + 8], [end - 12, base + rise - 8], [x + 10, base + rise - 10]],
                    "closed": true,
                }));
            }
            x = end;
            i += 1;
        }
    }
    s.execute("face_linework", &json!({"host":host,"face":face,"style":"Thin Lines","curves":joints})).unwrap();
    s.execute(
        "survey_area",
        &json!({"host":host,"face":face,"item":"Surface erosion","outline":[[930,890],[1510,1030],[1830,870],[1725,525],[1080,565]]}),
    )
    .unwrap();
    s.execute(
        "face_linework",
        &json!({"host":host,"face":face,"style":"Wide Lines","fill":"Diagonal Up",
            "curves":[{"points":[[5250,3090],[5900,3350],[6540,3280],[6470,2990],[5540,2780]],"closed":true}]}),
    )
    .unwrap();
    h.state_mut().open_unrolled(host, face);
    h.run();
    assert_eq!(h.state().sheet, Sheet::Unrolled);
    assert_eq!(h.state().unrolled_face(), Some((gid(&h, host), face)));
    picture(&mut h, "unrolled-masonry-elevation-1280");
}

#[test]
fn unrolled_measure_and_dimension_snap_to_developed_endpoints_without_changing_the_project() {
    let mut h = app(ARC_WALL);
    let id = ids(&h, "wall")[0];
    let model = Arc::clone(&h.state().session.model);
    let chart = model.face_chart(model.guid(id), FaceId::Exterior).unwrap();
    let w = width(&chart);
    let length = P2(w, 0.0);
    h.state_mut().open_unrolled(id, FaceId::Exterior);
    h.run();
    let near_corners = [P2(12.0, 12.0), P2(w - 10.0, 10.0)];
    h.state_mut().set_tool(Tool::Measure(None));
    h.run();
    draw(&mut h, &near_corners);
    let (a, b) = h.state().measured.unwrap();
    near(a, P2(0.0, 0.0));
    near(b, length);
    assert!((a.dist(b) - w).abs() < 0.001);
    h.state_mut().set_tool(Tool::Dimension(DimMode::Aligned, vec![]));
    h.run();
    draw(&mut h, &near_corners);
    draw(&mut h, &[P2(3200.0, 900.0)]);
    let dims = h.state().unrolled.as_ref().unwrap().dimension_points();
    assert_eq!(dims.len(), 1);
    near(dims[0].0, a);
    near(dims[0].1, b);
    h.state_mut().set_tool(Tool::Dimension(DimMode::Auto, vec![]));
    h.run();
    draw(&mut h, &[P2(12.0, 12.0), P2(10.0, 3890.0), P2(1200.0, 3900.0)]);
    let dims = h.state().unrolled.as_ref().unwrap().dimension_points();
    assert_eq!(dims.len(), 2);
    near(dims[1].0, a);
    near(dims[1].1, P2(0.0, 3900.0));
    h.state_mut().close_view(Sheet::Unrolled);
    h.run();
    assert!(h.state().unrolled.is_none());
    assert!(Arc::ptr_eq(&model, &h.state().session.model));
}

#[test]
fn unrolled_dimensions_follow_the_host_chart_through_model_edits_and_undo() {
    let mut h = app(ARC_WALL);
    let host = ids(&h, "wall")[0];
    let chart = h.state().session.model.face_chart(gid(&h, host), FaceId::Exterior).unwrap();
    let w = width(&chart);
    h.state_mut().open_unrolled(host, FaceId::Exterior);
    h.run();
    h.state_mut().set_tool(Tool::Dimension(DimMode::Aligned, vec![]));
    h.run();
    draw(&mut h, &[P2(12.0, 12.0), P2(w - 10.0, 10.0), P2(3200.0, 900.0)]);
    assert_eq!(h.state().unrolled.as_ref().unwrap().dimension_points().len(), 1);
    h.state_mut().unrolled.as_mut().unwrap().pending.push(P2(100.0, 100.0));

    h.state_mut().session.execute("wall", &json!({"points": [[0, 10000], [4000, 10000]]})).unwrap();
    h.run();
    let view = h.state().unrolled.as_ref().unwrap();
    assert_eq!(view.dimension_points().len(), 1);
    assert_eq!(view.pending, vec![P2(100.0, 100.0)]);

    h.state_mut().session.execute("modify", &json!({"id": host, "height": 4200})).unwrap();
    h.run();
    let view = h.state().unrolled.as_ref().unwrap();
    assert!(view.dimension_points().is_empty());
    assert!(view.pending.is_empty());

    draw(&mut h, &[P2(12.0, 12.0), P2(w - 10.0, 10.0), P2(3200.0, 900.0)]);
    assert_eq!(h.state().unrolled.as_ref().unwrap().dimension_points().len(), 1);
    h.state_mut().unrolled.as_mut().unwrap().pending.push(P2(100.0, 100.0));
    h.state_mut().session.execute("undo", &json!({})).unwrap();
    h.run();
    let view = h.state().unrolled.as_ref().unwrap();
    assert!(view.dimension_points().is_empty());
    assert!(view.pending.is_empty());
}

#[test]
fn close_inactive_removes_the_unrolled_view_state_with_its_tab() {
    let mut h = app(ARC_WALL);
    let host = ids(&h, "wall")[0];
    h.state_mut().open_unrolled(host, FaceId::Exterior);
    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    press(&mut h, "View");
    from_list(&mut h, "Windows", "Close Inactive");
    assert!(!h.state().views.contains(&Sheet::Unrolled));
    assert!(h.state().unrolled.is_none());
}

#[test]
fn unrolled_view_command_rejects_flat_faces_and_opens_selected_linework() {
    let mut h = app(ARC_WALL);
    let id = ids(&h, "wall")[0];
    press(&mut h, "View");
    h.get_by_label("Unrolled Elevation").scroll_to_me();
    h.run();
    press(&mut h, "Unrolled Elevation");
    assert_eq!(h.state().sheet, Sheet::View3D);
    assert_eq!(h.state().tool, Tool::Unroll);
    h.state_mut().model_face_click(Some((id, FaceId::Top)));
    assert!(h.state().status.error);
    assert!(h.state().unrolled.is_none());
    let add = h
        .state_mut()
        .session
        .execute(
            "face_linework",
            &json!({"host":id, "face":"interior",
        "style":"Thin Lines", "curves":[{"start":[500,500],"end":[3500,2000]}]}),
        )
        .unwrap();
    let mark = add["id"].as_u64().unwrap();
    h.state_mut().selection = vec![mark];
    h.state_mut().set_tool(Tool::Unroll);
    h.run();
    assert_eq!(h.state().unrolled_face(), Some((gid(&h, id), FaceId::Interior)));
    assert!(h.state_mut().unrolled_owners().contains(&mark));
    h.state_mut().open_sheet(Sheet::View3D);
    h.state_mut().session.execute("delete", &json!({"id":mark})).unwrap();
    h.state_mut().open_sheet(Sheet::Unrolled);
    h.run();
    assert!(!h.state_mut().unrolled_owners().contains(&mark));
}

#[test]
fn unrolled_exterior_puts_the_start_on_the_right_as_in_a_front_elevation() {
    let mut h = app(ARC_WALL);
    let host = ids(&h, "wall")[0];
    let face = FaceId::Exterior;
    let s = &mut h.state_mut().session;
    let view = s.execute("elevation", &json!({"start":[7800,3000],"end":[-1000,3000]})).unwrap()["id"].as_u64().unwrap();
    let mark = s
        .execute(
            "face_linework",
            &json!({"host":host,"face":"exterior","style":"Thin Lines",
        "curves":[{"start":[500,1000],"end":[500,2000]}]}),
        )
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    let chart = s.model.face_chart(s.model.guid(host), face).unwrap();
    let a = P2(500.0, 1500.0);
    let b = P2(6900.0, 1500.0);
    h.state_mut().open_sheet(Sheet::Section(view));
    h.run();
    let regular = h.state().canvas.view(view).unwrap();
    let (cam, _) = bimcraft_core::render::section_camera(&h.state().session.model, view, regular).unwrap();
    assert!(cam.project(chart.point(a)).0 > cam.project(chart.point(b)).0);

    h.state_mut().open_unrolled(host, face);
    h.run();
    let start = screen(&h, developed_uv(&chart, a));
    let end = screen(&h, developed_uv(&chart, b));
    let center = h.state().view_rect.center().x;
    assert!(start.x > center && end.x < center);
    click_at(&mut h, start);
    assert_eq!(h.state().selection, [mark]);
    click_at(&mut h, end);
    assert!(h.state().selection.is_empty());
}

#[test]
fn unrolled_linework_is_pickable_and_editable_in_a_regular_elevation() {
    let mut h = wide(r#"wall {"points":[[0,0],[12000,0]],"arc":-140,"height":3000}"#);
    let host = ids(&h, "wall")[0];
    let face = FaceId::Interior;
    let view =
        h.state_mut().session.execute("elevation", &json!({"start":[-1000,-1000],"end":[13000,-1000]})).unwrap()["id"].as_u64().unwrap();
    let chart = h.state().session.model.face_chart(gid(&h, host), face).unwrap();
    // Use exact 10 mm grid points in both editors so the round trip can be checked to 1 mm.
    let a = P2(4900.0, 850.0);
    let b = P2(10400.0, 850.0);
    let moved = P2(a.0, 2250.0);
    let before = (a + b) * 0.5;
    let after = (moved + b) * 0.5;
    let elevation_point = |h: &Harness<BimApp>, q: P2| {
        let app = h.state();
        let camera_view = app.canvas.view(view).unwrap();
        let (cam, _) = bimcraft_core::render::section_camera(&app.session.model, view, camera_view).unwrap();
        let (x, y, _) = cam.project(chart.point(stored_uv(&chart, q)));
        app.canvas.rect.min + vec2(x as f32, y as f32)
    };

    h.state_mut().open_unrolled(host, face);
    h.run();
    h.state_mut().set_tool(Tool::FaceLinework);
    h.run();
    draw(&mut h, &[a, b]);
    let mark = finish(&mut h);
    h.state_mut().selection.clear();
    draw(&mut h, &[before]);
    assert_eq!(h.state().selection, [mark]);

    h.state_mut().open_sheet(Sheet::Section(view));
    h.state_mut().selection.clear();
    h.run();
    let at = elevation_point(&h, before);
    click_at(&mut h, at);
    assert_eq!(h.state().selection, [mark]);
    h.get_by_label("Edit Sketch").scroll_to_me();
    h.run();
    press(&mut h, "Edit Sketch");
    assert_eq!(h.state().sheet, Sheet::Section(view));
    assert!(h.state().sketch.is_some(), "{:?}", h.state().status);
    let from = elevation_point(&h, a);
    let to = elevation_point(&h, moved);
    drag_screen(&mut h, from, to, PointerButton::Primary);
    h.get_by_label("Finish Edit Mode").scroll_to_me();
    h.run();
    press(&mut h, "Finish Edit Mode");
    assert!(h.state().sketch.is_none(), "{:?}", h.state().status);
    assert_eq!(h.state().selection, [mark]);
    let Some(Element::FaceLinework(linework)) = h.state().session.model.elements.get(mark) else { panic!("face linework") };
    near(linework.curves[0].start(), stored_uv(&chart, moved));

    h.state_mut().open_sheet(Sheet::Unrolled);
    h.state_mut().selection.clear();
    h.run();
    draw(&mut h, &[before]);
    assert!(!h.state().selection.contains(&mark), "the old stroke is still pickable");
    draw(&mut h, &[after]);
    assert_eq!(h.state().selection, [mark]);
}

#[test]
fn unrolled_seam_split_and_trim_keep_curves_on_their_stored_turns() {
    let mut h = app(r#"column {"type":"Round 300","at":[0,0],"height":2500}"#);
    let host = ids(&h, "column")[0];
    let face = FaceId::Side(0);
    let chart = h.state().session.model.face_chart(gid(&h, host), face).unwrap();
    let period = width(&chart);
    let a = P2(period - 140.0, 950.0);
    let b = P2(period + 300.0, 950.0);
    let id = h
        .state_mut()
        .session
        .execute(
            "face_linework",
            &json!({"host":host,"face":face,"style":"Thin Lines","curves":[
                {"start":a,"end":b}, {"start":[180,650],"end":[180,1250]}
            ]}),
        )
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    h.state_mut().open_unrolled(host, face);
    h.run();
    draw(&mut h, &[P2(90.0, 950.0)]);
    assert_eq!(h.state().selection, [id]);
    edit(&mut h, "Edit Sketch");

    h.state_mut().set_tool(Tool::Split);
    h.run();
    draw(&mut h, &[P2(90.0, 950.0)]);
    let sk = h.state().sketch.as_ref().unwrap();
    assert_eq!(sk.lines.len(), 3);
    let split = sk.lines[0].curve.end();
    assert!(split.0 > period);
    near(sk.lines[2].curve.start(), split);
    near(sk.lines[2].curve.end(), b);

    h.state_mut().set_tool(Tool::Trim(None));
    h.run();
    draw(&mut h, &[P2(135.0, 950.0), P2(180.0, 1080.0)]);
    assert_eq!(finish(&mut h), id);
    let Some(Element::FaceLinework(mark)) = h.state().session.model.elements.get(id) else { panic!("face linework") };
    near(mark.curves[0].start(), a);
    near(mark.curves[0].end(), split);
    near(mark.curves[1].start(), P2(180.0, 950.0));
    near(mark.curves[2].start(), split);
    near(mark.curves[2].end(), P2(period + 180.0, 950.0));
}
