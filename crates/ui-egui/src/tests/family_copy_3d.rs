//! Ctrl and a drag in a family's {3D} view and in the adaptive modeller copy the selection to where it is let go, as in a family's
//! plan: the originals stay, the copies are selected, one step of the history; Ctrl as the button comes up decides between a copy
//! and a move; Escape, and a drag without Ctrl, copy nothing.
use super::adaptive_modelling::two_points;
use super::family_drag_move::{ed, family, family_with, pick, points, status, untouched};
use super::family_modify_3d::in_3d;
use super::family_views::{editor, open, view};
use super::project_copy_drag::{let_go, press_to};
use super::*;
use crate::editor::select_box::Picked;
use bimcraft_core::family::views::Which;

const CTRL: Modifiers = Modifiers::COMMAND;
/// On form A's top, in the Movers family.
const ON_A: [f64; 3] = [300.0, 300.0, 300.0];

fn at(h: &Harness<BimApp>, p: [f64; 3]) -> Pos2 {
    h.state().family_screen3(p).expect("{3D} drawn")
}

/// How far form `i`'s first corner is from `was`.
fn gone(h: &Harness<BimApp>, i: usize, was: [f64; 2]) -> [f64; 2] {
    let p = points(h, i)[0];
    [p[0] - was[0], p[1] - was[1]]
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 5.0 && (a[1] - b[1]).abs() < 5.0
}

#[test]
fn ctrl_and_a_drag_in_3d_copy_the_form_it_begins_on_along_the_work_plane() {
    let mut h = in_3d();
    let was = points(&h, 0);
    let forms = family(&h).forms.len();
    let (a, b) = (at(&h, ON_A), at(&h, [300.0, -400.0, 300.0]));
    let cam = editor(&h).orbit.camera;
    press_to(&mut h, a, b, CTRL);
    assert!(h.state().prompt().contains("Copying"), "{}", h.state().prompt());
    let_go(&mut h, b, CTRL);
    assert_eq!(family(&h).forms.len(), forms + 1, "{}", status(&h));
    assert_eq!(points(&h, 0), was, "the original stays");
    assert!(close(gone(&h, 1, was[0]), [0.0, -700.0]), "{:?} {}", gone(&h, 1, was[0]), status(&h));
    assert_eq!((editor(&h).selection.items(), editor(&h).steps()), (&[Picked::Form(1)][..], 1));
    assert_eq!(editor(&h).orbit.camera.map(|c| (c.azimuth, c.target)), cam.map(|c| (c.azimuth, c.target)), "the view stays");
    h.state_mut().family_undo();
    h.run();
    assert_eq!(family(&h).forms.len(), forms);
}

#[test]
fn in_3d_ctrl_let_go_first_moves_and_escape_and_a_plain_drag_copy_nothing() {
    let mut h = in_3d();
    let was = points(&h, 0);
    let forms = family(&h).forms.len();
    let (a, b) = (at(&h, ON_A), at(&h, [300.0, -400.0, 300.0]));
    press_to(&mut h, a, b, CTRL);
    key(&mut h, Key::Escape);
    let_go(&mut h, b, CTRL);
    assert!(family(&h).forms.len() == forms && untouched(&h), "{}", status(&h));
    press_to(&mut h, a, b, CTRL);
    let_go(&mut h, b, Modifiers::NONE);
    assert_eq!(family(&h).forms.len(), forms);
    assert!(close(gone(&h, 0, was[0]), [0.0, -700.0]), "it moved: {:?} {}", gone(&h, 0, was[0]), status(&h));
    // Without Ctrl a drag from a form stays the view's.
    let moved = points(&h, 0);
    let (a, b) = (at(&h, [300.0, -400.0, 300.0]), at(&h, [300.0, 300.0, 300.0]));
    press_to(&mut h, a, b, Modifiers::NONE);
    let_go(&mut h, b, Modifiers::NONE);
    assert_eq!((family(&h).forms.len(), points(&h, 0)), (forms, moved));
}

#[test]
fn a_ctrl_drag_in_3d_adds_the_form_under_it_and_snaps_to_the_family_as_it_was() {
    let mut h = in_3d();
    pick(&mut h, &[Picked::Form(1)]);
    let forms = family(&h).forms.len();
    let (was, other) = (points(&h, 0), points(&h, 1));
    let (a, b) = (at(&h, ON_A), at(&h, [300.0, 1300.0, 300.0]));
    press_to(&mut h, a, b, CTRL);
    // The pointer let rest where it is: nothing it snaps to follows the copies, so they stay put.
    let first = points(&h, 1);
    for _ in 0..3 {
        h.hover_at(b);
        h.run();
    }
    assert_eq!(points(&h, 1), first);
    let_go(&mut h, b, CTRL);
    assert_eq!(family(&h).forms.len(), forms + 2, "{}", status(&h));
    assert_eq!((points(&h, 0), points(&h, 2)), (was, other), "both originals stay");
    let mut sel = editor(&h).selection.items().to_vec();
    sel.sort();
    assert_eq!(sel, [Picked::Form(1), Picked::Form(3)]);
}

#[test]
fn a_3d_view_beside_the_active_one_takes_no_copy_drag() {
    let (mut h, _) = open(&family_with(""), "Movers");
    view(&mut h, Some(Which::Plan));
    view(&mut h, None);
    view(&mut h, Some(Which::Plan));
    ed(&mut h).views.tiled = true;
    for _ in 0..6 {
        h.run();
    }
    assert!(ed(&mut h).views.tiled);
    let forms = family(&h).forms.len();
    // {3D}'s tile, whichever of the two it is: the one the plan, the active view, isn't drawn in.
    let plan = editor(&h).views.pane.expect("the plan drawn");
    let window = h.state().pane;
    let a = pos2(window.left() + window.right() - plan.center().x, plan.center().y);
    assert!(!plan.contains(a) && window.contains(a), "{plan:?} {window:?}");
    let b = a + vec2(60.0, 40.0);
    press_to(&mut h, a, b, CTRL);
    assert!(!editor(&h).moving());
    let_go(&mut h, b, CTRL);
    assert_eq!(family(&h).forms.len(), forms);
}

fn definition(h: &Harness<BimApp>) -> bimcraft_core::adaptive::Definition {
    h.state().active_family().and_then(|e| e.adaptive.clone()).expect("an adaptive family")
}

/// Where each point of the adaptive family is.
fn origins(h: &Harness<BimApp>) -> Vec<[f64; 3]> {
    let d = definition(h);
    let r = d.evaluate(&Default::default(), &d.preview);
    d.nodes.iter().filter_map(|n| r.origin(&n.id)).collect()
}

fn on_model(h: &Harness<BimApp>, p: [f64; 3]) -> Pos2 {
    h.state().active_family().map(|e| e.modeller.screen(p)).unwrap()
}

fn chosen(h: &Harness<BimApp>) -> Vec<String> {
    h.state().active_family().unwrap().modeller.selection.clone()
}

#[test]
fn ctrl_and_a_drag_in_the_adaptive_modeller_copy_the_selection_in_one_step() {
    let mut h = two_points();
    let was = origins(&h);
    assert_eq!(was.len(), 2);
    let ids: Vec<String> = definition(&h).nodes.iter().map(|n| n.id.clone()).collect();
    h.state_mut().active_family_mut().unwrap().modeller.selection = vec![ids[0].clone()];
    h.run();
    let steps = editor(&h).steps();
    // From the other point: it is added, and both are copied.
    let to = [was[1][0], was[1][1] - 900.0, was[1][2]];
    let (a, b) = (on_model(&h, was[1]), on_model(&h, to));
    press_to(&mut h, a, b, CTRL);
    assert!(h.state().prompt().contains("Copying"), "{}", h.state().prompt());
    assert_eq!(chosen(&h), ids);
    let_go(&mut h, b, CTRL);
    let now = origins(&h);
    assert_eq!((now.len(), &now[..2]), (4, &was[..]), "the originals stay: {}", h.state().status.text);
    assert!((now[3][1] - to[1]).abs() < 10.0 && (now[3][0] - to[0]).abs() < 10.0, "{now:?}");
    let sel = chosen(&h);
    assert!(sel.len() == 2 && sel.iter().all(|id| !ids.contains(id)), "the copies are selected: {sel:?}");
    assert_eq!(editor(&h).steps(), steps + 1);
    h.state_mut().family_undo();
    h.run();
    assert_eq!(origins(&h), was);
}

#[test]
fn in_the_adaptive_modeller_ctrl_let_go_first_moves_and_escape_gives_it_up() {
    let mut h = two_points();
    let was = origins(&h);
    let to = [was[1][0], was[1][1] - 900.0, was[1][2]];
    let before = chosen(&h);
    let (a, b) = (on_model(&h, was[1]), on_model(&h, to));
    press_to(&mut h, a, b, CTRL);
    key(&mut h, Key::Escape);
    let_go(&mut h, b, CTRL);
    assert_eq!((origins(&h), chosen(&h)), (was.clone(), before));
    h.state_mut().active_family_mut().unwrap().modeller.selection.clear();
    press_to(&mut h, a, b, CTRL);
    let_go(&mut h, b, Modifiers::NONE);
    let now = origins(&h);
    assert_eq!((now.len(), now[0]), (2, was[0]));
    assert!((now[1][1] - to[1]).abs() < 10.0, "{now:?}");
}

#[test]
fn a_copy_dragged_onto_a_point_takes_its_place_and_from_empty_space_ctrl_still_boxes() {
    let mut h = two_points();
    let was = origins(&h);
    // Selected already, so the press moves nothing in the window.
    let first = definition(&h).nodes[0].id.clone();
    h.state_mut().active_family_mut().unwrap().modeller.selection = vec![first.clone()];
    h.run();
    let (a, b) = (on_model(&h, was[0]), on_model(&h, was[1]) + vec2(3.0, 2.0));
    press_to(&mut h, a, b, CTRL);
    let_go(&mut h, b, CTRL);
    let now = origins(&h);
    assert_eq!(now.len(), 3, "{}", h.state().status.text);
    assert!((0..3).all(|i| (now[2][i] - was[1][i]).abs() < 1e-6), "exactly on it: {now:?}");
    h.state_mut().active_family_mut().unwrap().modeller.selection = vec![first.clone()];
    h.run();
    let p = on_model(&h, was[1]);
    press_to(&mut h, p - vec2(40.0, 40.0), p + vec2(40.0, 40.0), CTRL);
    let_go(&mut h, p + vec2(40.0, 40.0), CTRL);
    let sel = chosen(&h);
    assert!(sel.contains(&first) && sel.len() == 3, "added to it: {sel:?}");
    assert_eq!(origins(&h).len(), 3);
}

#[test]
fn a_ctrl_drag_from_a_line_above_the_work_plane_is_measured_from_the_line() {
    let mut h = two_points();
    let line = {
        let ed = h.state_mut().active_family_mut().unwrap();
        let d = ed.adaptive.as_mut().unwrap();
        let ends: Vec<String> = [[0., 1500., 3000.], [2000., 1500., 3000.]].map(|p| d.add_point(p)).to_vec();
        d.add_point([500., -900., 3000.]);
        let line = d.add_chain(&ends, false).unwrap();
        ed.modeller.selection = vec![line.clone()];
        line
    };
    h.run();
    h.run();
    let was = origins(&h);
    let (a, b) = (on_model(&h, [500., 1500., 3000.]), on_model(&h, [500., -900., 3000.]));
    press_to(&mut h, a, b, CTRL);
    let_go(&mut h, b, CTRL);
    let now = origins(&h);
    assert_eq!(now.len(), was.len() + 2, "{}", h.state().status.text);
    assert_ne!(chosen(&h), [line], "the copy is selected");
    for (p, y) in now[was.len()..].iter().zip([-900.0, -900.0]) {
        assert!((p[2] - 3000.0).abs() < 1.0 && (p[1] - y).abs() < 30.0, "at the line's height, not twice it: {now:?}");
    }
}

#[test]
fn in_the_adaptive_modeller_a_ctrl_press_held_still_copies_nothing() {
    let mut h = two_points();
    // On a line between its ends, where a point pressed doesn't snap back to itself.
    let ed = h.state_mut().active_family_mut().unwrap();
    let d = ed.adaptive.as_mut().unwrap();
    let ends: Vec<String> = d.nodes.iter().map(|n| n.id.clone()).collect();
    d.add_chain(&ends, false).unwrap();
    h.run();
    h.run();
    let was = origins(&h);
    let a = on_model(&h, [900., 0., 0.]);
    press_to(&mut h, a, a + vec2(3.0, 0.0), CTRL);
    for _ in 0..6 {
        h.run();
    }
    let_go(&mut h, a + vec2(3.0, 0.0), CTRL);
    assert_eq!(origins(&h), was);
}

#[test]
fn a_ctrl_drag_from_the_end_of_a_selected_line_begins_at_the_point() {
    let mut h = two_points();
    let ids = {
        let ed = h.state_mut().active_family_mut().unwrap();
        let d = ed.adaptive.as_mut().unwrap();
        let ends: Vec<String> = d.nodes.iter().map(|n| n.id.clone()).collect();
        d.add_point([1000., -1500., 0.]);
        let line = d.add_chain(&ends, false).unwrap();
        ed.modeller.selection = vec![line.clone()];
        [line, ends[1].clone()]
    };
    h.run();
    h.run();
    let was = origins(&h);
    // Pressed a little off the point, on the line it ends: the point is what a hover lights there.
    let (a, b) = (on_model(&h, [2000., 0., 0.]) + vec2(-3.0, 1.0), on_model(&h, [1000., -1500., 0.]));
    press_to(&mut h, a, b, CTRL);
    assert_eq!(chosen(&h), ids);
    let_go(&mut h, b, CTRL);
    let now = origins(&h);
    let exact = now[was.len()..].iter().any(|p| (0..3).all(|i| (p[i] - [1000., -1500., 0.][i]).abs() < 1e-6));
    assert!(exact, "the end's copy lands on the point: {now:?}");
}

#[test]
fn in_the_adaptive_modeller_a_ctrl_drag_turns_the_view_where_ctrl_is_the_orbit_key() {
    let mut h = two_points();
    h.state_mut().orbit_modifier = crate::orbit::OrbitModifier::Command;
    h.run();
    let (was, sel) = (origins(&h), chosen(&h));
    let held = Modifiers { mac_cmd: true, command: true, ..Modifiers::NONE };
    let a = on_model(&h, was[1]);
    press_to(&mut h, a, a + vec2(90.0, 40.0), held);
    let_go(&mut h, a + vec2(90.0, 40.0), held);
    assert_eq!((origins(&h), chosen(&h)), (was.clone(), sel));
    assert!(on_model(&h, was[1]).distance(a) > 10.0, "the view turned");
}

#[test]
fn a_ctrl_drag_takes_the_chain_tab_lit_whole() {
    let mut h = two_points();
    let lines = {
        let d = h.state_mut().active_family_mut().unwrap().adaptive.as_mut().unwrap();
        let [a, b] = [0, 1].map(|i| d.nodes[i].id.clone());
        let c = d.add_point([4000., 0., 0.]);
        let lines = [[a, b.clone()], [b, c]].map(|ends| d.add_chain(&ends, false).unwrap());
        h.state_mut().active_family_mut().unwrap().modeller.selection.clear();
        lines
    };
    h.run();
    h.run();
    let was = origins(&h);
    let a = on_model(&h, [900., 0., 0.]);
    h.hover_at(a);
    h.run();
    key(&mut h, Key::Tab);
    assert_eq!(h.state().active_family().unwrap().modeller.chain.len(), 2, "Tab lights the chain");
    let b = on_model(&h, [900., -1500., 0.]);
    press_to(&mut h, a, b, CTRL);
    let sel = chosen(&h);
    assert!(sel.len() == 2 && lines.iter().all(|l| sel.contains(l)), "{sel:?}");
    let_go(&mut h, b, CTRL);
    assert_eq!(origins(&h).len(), was.len() + 3, "{}", h.state().status.text);
}
