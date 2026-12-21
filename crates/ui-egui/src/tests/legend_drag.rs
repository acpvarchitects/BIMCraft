//! A colour fill's legend dragged with the mouse (`legend_drag.rs`): in an elevation, a plan and the 3D view it stands where it
//! is let go, one undo puts it back, a view that follows a template keeps following it, and a drag from anything else does
//! what it did.

use super::*;

fn exec(h: &mut Harness<BimApp>, id: &str, p: Value) -> Value {
    let r = h.state_mut().session.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"));
    h.run();
    r
}

fn first(v: &Value) -> Id {
    v["ids"].get(0).or(Some(&v["id"])).and_then(Value::as_u64).unwrap()
}

/// A wall 6 m long with a metre square of crust on its exterior, a floor with one on its top, and an elevation that sees the
/// wall: the wall and the elevation.
fn surveyed(h: &mut Harness<BimApp>) -> (Id, Id) {
    let w = first(&exec(h, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    exec(
        h,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[1000, 500], [2000, 500], [2000, 1500], [1000, 1500]], "condition": "crust"}),
    );
    let f = first(&exec(h, "floor", json!({"boundary": [[0, 500], [6000, 500], [6000, 5000], [0, 5000]]})));
    exec(
        h,
        "survey_area",
        json!({"host": f, "face": "top", "outline": [[500, 1000], [1500, 1000], [1500, 2000], [500, 2000]], "condition": "crust"}),
    );
    let e = first(&exec(h, "elevation", json!({"on": w, "at": [3000, -3000]})));
    (w, e)
}

/// Where view `view`'s survey area legend stands, as the colour fill in force has it.
fn legend(h: &Harness<BimApp>, view: Id) -> P2 {
    let m = &h.state().session.model;
    let g = bimcraft_core::graphics::graphics_of(m, view).expect("a view").resolved(m);
    g.colour_fills["surveyarea"].legend.expect("a legend placed")
}

/// A primary drag from `grab` past the top left of the legend standing at `top_left` on screen, `by` on.
fn drag_legend(h: &mut Harness<BimApp>, top_left: Pos2, by: egui::Vec2) {
    let from = top_left + vec2(20.0, 15.0);
    drag_screen(h, from, from + by, PointerButton::Primary);
}

#[test]
fn a_legend_dragged_in_an_elevation_stands_where_it_was_let_go_and_one_undo_puts_it_back() {
    let mut h = app("");
    let (_, e) = surveyed(&mut h);
    exec(&mut h, "colour_fill", json!({"view": e, "by": "Condition", "legend": [0, 2800]}));
    h.state_mut().open_sheet(Sheet::Section(e));
    h.run();
    let was = legend(&h, e);
    let top_left = h.state().screen(was);
    let by = vec2(60.0, 40.0);
    drag_legend(&mut h, top_left, by);
    let now = legend(&h, e);
    assert_ne!(now, was, "{}", h.state().status.text);
    let landed = h.state().screen(now);
    assert!((landed - (top_left + by)).length() < 1.0, "let go at {:?}, stands at {landed:?}", top_left + by);
    assert!(h.state().selection.is_empty(), "the press on the legend took no element: {:?}", h.state().selection);
    // Where it stands rides in the file.
    let text = h.state().session.model.to_json().unwrap();
    assert_eq!(bimcraft_core::model::Model::read(&text).unwrap().0, *h.state().session.model);
    // One step to undo.
    exec(&mut h, "undo", json!({}));
    assert_eq!(legend(&h, e), was);
}

#[test]
fn a_legend_dragged_in_a_plan_moves_and_a_drag_from_a_wall_still_moves_the_wall() {
    let mut h = app("");
    let (w, _) = surveyed(&mut h);
    exec(&mut h, "colour_fill", json!({"view": 100000, "by": "Condition", "legend": [-2000, 6000]}));
    h.state_mut().open_sheet(Sheet::Plan(100000));
    h.run();
    let was = legend(&h, 100000);
    let top_left = h.state().screen(was);
    let by = vec2(-30.0, 50.0);
    drag_legend(&mut h, top_left, by);
    let now = legend(&h, 100000);
    assert!((h.state().screen(now) - (top_left + by)).length() < 1.0, "{was:?} to {now:?}");
    // A drag that starts on the wall, not on the legend, moves the wall as it did; the legend stays.
    let ends = |h: &Harness<BimApp>| h.state().session.model.wall(w).map(|x| (x.start, x.end)).unwrap();
    let before = ends(&h);
    drag(&mut h, P2(3000.0, 0.0), P2(3000.0, -1000.0));
    assert_ne!(ends(&h), before, "the wall moved: {}", h.state().status.text);
    assert_eq!(legend(&h, 100000), now);
}

#[test]
fn a_legend_dragged_over_the_3d_view_moves_by_the_paper_it_crossed_and_leaves_the_camera() {
    let mut h = app("");
    surveyed(&mut h);
    let view = exec(&mut h, "colour_fill", json!({"view": "{3D}", "by": "Condition", "legend": [10, 10]}))["view"].as_u64().unwrap();
    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    let cam = h.state().orbit.camera;
    let k = bimcraft_core::sheet::DENSITY as f32;
    let top_left = h.state().orbit.rect.min + vec2(10.0 * k, 10.0 * k);
    drag_legend(&mut h, top_left, vec2(60.0, 40.0));
    let now = legend(&h, view);
    let want = P2(10.0 + 60.0 / f64::from(k), 10.0 + 40.0 / f64::from(k));
    assert!((now.0 - want.0).abs() < 0.1 && (now.1 - want.1).abs() < 0.1, "{now:?}, not {want:?}");
    assert_eq!(h.state().orbit.camera, cam, "the hand didn't turn the view");
}

#[test]
fn a_view_that_follows_a_template_keeps_following_it_when_its_legend_is_dragged() {
    let mut h = app("");
    let (w, e) = surveyed(&mut h);
    let e2 = first(&exec(&mut h, "elevation", json!({"on": w, "at": [1500, -4000]})));
    exec(&mut h, "colour_fill", json!({"view": e, "by": "Condition", "legend": [0, 2800]}));
    exec(&mut h, "template", json!({"name": "Survey", "from": e, "controls": ["colour_fills"]}));
    exec(&mut h, "graphics", json!({"view": e2, "template": "Survey"}));
    h.state_mut().open_sheet(Sheet::Section(e2));
    h.run();
    let was = legend(&h, e2);
    let top_left = h.state().screen(was);
    drag_legend(&mut h, top_left, vec2(50.0, 30.0));
    assert_ne!(legend(&h, e2), was, "{}", h.state().status.text);
    let m = &h.state().session.model;
    let template = bimcraft_core::graphics::graphics_of(m, e2).and_then(|g| g.template.clone());
    assert_eq!(template.as_deref(), Some("Survey"), "it still follows the template");
    assert_eq!(legend(&h, e), P2(0.0, 2800.0), "the template's source keeps its own");
}
