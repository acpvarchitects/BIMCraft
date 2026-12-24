//! Copy's Multiple, on until unticked, the same in the project, in a family and in the adaptive modeller: each click places copies of
//! the copies the last one placed, measured from where they went, a typed distance too; each a step of the history; Escape stops.
use super::family_drag_move::{ed, family, pick, plan, points, status};
use super::family_selection::command;
use super::family_views::editor;
use super::*;
use crate::adaptive_view::Draw;
use crate::editor::modify::Tool as M;
use crate::editor::select_box::Picked;

/// Where each column is, along x.
fn columns(h: &Harness<BimApp>) -> Vec<f64> {
    ids(h, "column").iter().map(|id| field(h, *id, "at")[0].as_f64().unwrap_or(f64::NAN)).collect()
}

fn one_column() -> Harness<'static, BimApp> {
    let mut h = wide("column {\"at\": [0, 3000]}");
    h.state_mut().selection = ids(&h, "column");
    h.run();
    h.state_mut().set_tool(Tool::Copy(None));
    h.run();
    h
}

#[test]
fn each_click_copies_the_last_copies_until_escape_and_each_is_a_step() {
    let mut h = one_column();
    let n = h.state().session.history().len();
    for x in [0.0, 1000.0, 3000.0, 3500.0] {
        click(&mut h, P2(x, 3000.0));
    }
    assert_eq!(columns(&h), [0.0, 1000.0, 3000.0, 3500.0], "{}", h.state().status.text);
    assert_eq!(h.state().session.history().len(), n + 3);
    assert_eq!(h.state().selection, [*ids(&h, "column").last().unwrap()], "the last copy is selected");
    assert_eq!(h.state().tool, Tool::Copy(Some(P2(3500.0, 3000.0))), "measured from it");
    key(&mut h, Key::Escape);
    key(&mut h, Key::Escape);
    assert_eq!(h.state().tool, Tool::Modify);
    click(&mut h, P2(6000.0, 1000.0));
    assert_eq!(columns(&h).len(), 4);
    h.state_mut().run("undo", json!({}));
    h.run();
    assert_eq!(columns(&h), [0.0, 1000.0, 3000.0], "one at a time");
}

#[test]
fn a_typed_distance_is_measured_from_the_last_copy() {
    let mut h = one_column();
    click(&mut h, P2(0.0, 3000.0));
    for typed in ["500", "1000", "250"] {
        let far = h.state().screen(P2(3500.0, 3000.0));
        h.hover_at(far);
        h.run();
        h.event(Event::Text(typed.into()));
        h.run();
        key(&mut h, Key::Enter);
    }
    assert_eq!(columns(&h), [0.0, 500.0, 1500.0, 1750.0], "{}", h.state().status.text);
}

#[test]
fn multiple_unticked_puts_the_tool_down_after_one_copy() {
    let mut h = one_column();
    h.get_by_label("Multiple").click();
    h.run();
    click(&mut h, P2(0.0, 3000.0));
    click(&mut h, P2(1000.0, 3000.0));
    assert_eq!((columns(&h), h.state().tool.clone()), (vec![0.0, 1000.0], Tool::Modify));
}

#[test]
fn in_a_section_and_in_3d_each_click_copies_the_last_copies_too() {
    let mut h = app(
        "wall {\"points\": [[0,0],[9000,0]], \"height\": 3000}\nwindow {\"at\": [1000, 0], \"sill\": 900}\nsection {\"name\": \"Side\", \"start\": [0, -3000], \"end\": [9000, -3000]}",
    );
    let section = ids(&h, "section")[0];
    h.state_mut().open_sheet(Sheet::Section(section));
    h.state_mut().selection = ids(&h, "window");
    h.state_mut().set_tool(Tool::Copy(None));
    h.run();
    for x in [1000.0, 3000.0, 6000.0] {
        click(&mut h, P2(x, 2700.0));
    }
    let offsets = |h: &Harness<BimApp>| -> Vec<f64> {
        ids(h, "window").iter().map(|id| field(h, *id, "at")[0].as_f64().unwrap_or(f64::NAN)).collect()
    };
    let at = offsets(&h);
    assert!(at.len() == 3 && (at[1] - 3000.0).abs() < 20.0 && (at[2] - 6000.0).abs() < 20.0, "{at:?} {}", h.state().status.text);
    assert_eq!(h.state().selection, [ids(&h, "window")[2]]);
    // The 3D view, on the level's plane.
    let mut h = app("column {\"at\": [0, 0]}\nfloor {\"boundary\": [[-1000,-1000],[9000,-1000],[9000,3000],[-1000,3000]]}");
    h.state_mut().selection = ids(&h, "column");
    press(&mut h, "Default 3D View");
    h.state_mut().set_tool(Tool::Copy(None));
    h.run();
    for x in [1500.0, 3000.0, 6000.0] {
        let p = h.state().screen3([x, 1500.0, 0.0]);
        click_at(&mut h, p);
    }
    let at = columns(&h);
    assert!(at.len() == 3 && (at[1] - 1500.0).abs() < 60.0 && (at[2] - 4500.0).abs() < 60.0, "{at:?} {}", h.state().status.text);
}

#[test]
fn a_family_starts_with_multiple_on_and_the_copies_of_the_copies_come_from_the_last() {
    let mut h = plan();
    pick(&mut h, &[Picked::Form(0)]);
    let n = family(&h).forms.len();
    command(&mut h, "Copy");
    for y in [300.0, 800.0, 1100.0] {
        let at = editor(&h).views.screen_of([300.0, y, 0.0]).expect("the plan");
        click_at(&mut h, at);
    }
    assert_eq!(family(&h).forms.len(), n + 2, "{}", status(&h));
    let ys: Vec<f64> = (0..3).map(|i| points(&h, i)[0][1]).collect();
    assert!((ys[1] - ys[0] - 500.0).abs() < 2.0 && (ys[2] - ys[0] - 800.0).abs() < 2.0, "{ys:?}");
    ed(&mut h).views.modify_options.multiple = false;
    let at = editor(&h).views.screen_of([300.0, 1300.0, 0.0]).expect("the plan");
    click_at(&mut h, at);
    assert!(!matches!(editor(&h).modify_in_hand(), Some(M::Move { .. })), "unticked, that was the last");
}

#[test]
fn the_adaptive_modellers_copy_has_the_multiple_box_and_copies_the_last_copies() {
    let mut h = super::adaptive_modelling::two_points();
    let on = |h: &Harness<BimApp>, x: f64, y: f64| h.state().active_family().unwrap().modeller.screen([x, y, 0.0]);
    let xs = |h: &Harness<BimApp>| -> Vec<f64> {
        let d = h.state().active_family().unwrap().adaptive.clone().unwrap();
        let r = d.evaluate(&Default::default(), &d.preview);
        d.nodes.iter().filter_map(|n| r.origin(&n.id)).map(|p| p[1].round()).collect()
    };
    let first = h.state().active_family().unwrap().adaptive.as_ref().unwrap().nodes[0].id.clone();
    {
        let m = &mut h.state_mut().active_family_mut().unwrap().modeller;
        (m.selection, m.tool) = (vec![first], Draw::Move { from: None, copy: true });
    }
    h.run();
    assert!(h.query_by_label("Multiple").is_some(), "its Options Bar has the box");
    let steps = editor(&h).steps();
    for y in [0.0, -400.0, -1000.0] {
        let at = on(&h, 1000.0, y);
        click_at(&mut h, at);
    }
    let made = xs(&h);
    assert!(made.len() == 4 && (made[2] + 400.0).abs() < 15.0 && (made[3] + 1000.0).abs() < 15.0, "{made:?} {}", h.state().status.text);
    assert_eq!(editor(&h).steps(), steps + 2);
    assert!(h.state().prompt().contains("Multiple is on"), "{}", h.state().prompt());
    key(&mut h, Key::Escape);
    assert_eq!(h.state().active_family().unwrap().modeller.tool, Draw::Modify);
    // Unticked, one copy puts the tool down.
    h.state_mut().active_family_mut().unwrap().modeller.tool = Draw::Move { from: None, copy: true };
    h.run();
    h.get_by_label("Multiple").click();
    h.run();
    for y in [-1000.0, -1300.0] {
        let at = on(&h, 1000.0, y);
        click_at(&mut h, at);
    }
    assert_eq!((xs(&h).len(), h.state().active_family().unwrap().modeller.tool.clone()), (5, Draw::Modify));
}
