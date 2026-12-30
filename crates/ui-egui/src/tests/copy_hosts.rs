//! Keep host, on until unticked wherever something is copied: a copy stays on what its original is on, and off it goes on the
//! work plane. And the locks to what isn't copied: one that still holds comes along, one that doesn't is dropped and said.
use super::family_drag_copy::copy_drag as family_copy_drag;
use super::family_drag_move::{EDGE, ed, family, family_with, g, pick, plan, plan_of, status};
use super::family_selection::command;
use super::family_views::editor;
use super::project_copy_drag::copy_drag;
use super::*;
use crate::adaptive_view::Draw;
use crate::editor::select_box::Picked;
use bimcraft_core::adaptive::{Host, Operation};
use bimcraft_core::family::{PlaneRef, REF_LEVEL};
use bimcraft_core::hosting::HostRef;
use egui_kittest::kittest::NodeT;

/// A sign on the reference plane Raised, 500 up, and a plane Other, 900 up.
const SIGN: &str = r#"family {"name": "Sign", "category": "generic", "types": {"A": {}}, "options": {"work_plane_based": true}, "forms": [{"profile": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]], "to": 100}]}
reference_plane {"name": "Raised", "start": [0, 0, 500], "end": [10000, 0, 500], "up": [0, 1, 0]}
reference_plane {"name": "Other", "start": [0, 0, 900], "end": [10000, 0, 900], "up": [0, 1, 0]}
component {"family": "Sign", "at": [1000, 1000], "host": {"plane": "Raised"}}"#;

/// The plane each component is on, by its name.
fn planes(h: &Harness<BimApp>) -> Vec<Option<String>> {
    let m = &h.state().session.model;
    let named = |host: HostRef| match host {
        HostRef::Plane(g) => m.elements.id(g).and_then(|id| match m.elements.get(id) {
            Some(Element::RefPlane(p)) => Some(p.name.clone()),
            _ => None,
        }),
        _ => None,
    };
    m.elements
        .values()
        .filter_map(|e| if let Element::Component(c) = e { Some(c.host.and_then(|h| named(h.host))) } else { None })
        .collect()
}

fn signs(h: &mut Harness<BimApp>) {
    h.state_mut().selection =
        h.state().session.model.elements.iter().filter(|(_, e)| matches!(e, Element::Component(_))).map(|(id, _)| *id).take(1).collect();
    h.run();
}

#[test]
fn keep_host_is_on_and_off_it_takes_a_copy_off_its_plane_onto_its_level_in_a_plan() {
    let on = || Some("Raised".to_string());
    let mut h = wide(SIGN);
    signs(&mut h);
    h.state_mut().set_tool(Tool::Copy(None));
    h.run();
    let tick = h.get_by_label("Keep host");
    assert_eq!(tick.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True), "on to begin with");
    click(&mut h, P2(1500.0, 1500.0));
    click(&mut h, P2(4500.0, 1500.0));
    assert_eq!(planes(&h), [on(), on()], "{}", h.state().status.text);
    h.get_by_label("Keep host").click();
    h.run();
    click(&mut h, P2(4500.0, 3500.0));
    assert_eq!(planes(&h), [on(), on(), None], "{}", h.state().status.text);
    // A Ctrl+drag stays on the host whatever the box says; so does a paste.
    key(&mut h, Key::Escape);
    key(&mut h, Key::Escape);
    signs(&mut h);
    let (a, b) = (h.state().screen(P2(1000.0, 1500.0)), h.state().screen(P2(1000.0, 3500.0)));
    copy_drag(&mut h, a, b);
    assert_eq!(planes(&h), [on(), on(), None, on()], "{}", h.state().status.text);
    signs(&mut h);
    h.event(Event::Copy);
    h.run();
    let text = h.state().copied.clone().unwrap_or_default();
    h.event(Event::Paste(text));
    h.run();
    click(&mut h, P2(2500.0, 2500.0));
    assert_eq!(planes(&h), [on(), on(), None, on(), on()], "{}", h.state().status.text);
    assert!(!h.state().keep_host, "the box stays as it was left");
}

#[test]
fn keep_host_off_in_3d_puts_a_copy_on_the_views_work_plane() {
    let mut h = app(SIGN);
    signs(&mut h);
    press(&mut h, "Default 3D View");
    h.state_mut().run("work_plane", json!({"name": "Other"})).expect("the plane");
    h.state_mut().keep_host = false;
    h.state_mut().set_tool(Tool::Copy(None));
    h.run();
    for x in [1500.0, 5500.0] {
        let p = h.state().screen3([x, 1500.0, 900.0]);
        click_at(&mut h, p);
    }
    assert_eq!(planes(&h), [Some("Raised".into()), Some("Other".into())], "{}", h.state().status.text);
}

#[test]
fn a_face_keeps_a_copy_of_what_is_on_it_with_keep_host_off() {
    let mut h = app(
        r#"family {"name": "Lamp", "category": "generic", "types": {"A": {}}, "options": {"work_plane_based": true}, "forms": [{"profile": [[0, 0], [300, 0], [300, 300], [0, 300]], "to": 100}]}
wall {"points": [[0, 0], [9000, 0]], "height": 3000}"#,
    );
    let wall = ids(&h, "wall")[0];
    let made = h
        .state_mut()
        .run("component", json!({"family": "Lamp", "at": [2000, 100, 1000], "host": {"face": {"element": wall, "face": "exterior"}}}));
    let Some(lamp) = made.and_then(|v| v["id"].as_u64()) else { panic!("{}", h.state().status.text) };
    h.state_mut().keep_host = false;
    h.state_mut().selection = vec![lamp];
    h.state_mut().set_tool(Tool::Copy(None));
    h.run();
    click(&mut h, P2(2000.0, 1500.0));
    click(&mut h, P2(5000.0, 1500.0));
    let hosts: Vec<bool> = (h.state().session.model.elements.values())
        .filter_map(
            |e| if let Element::Component(c) = e { Some(matches!(c.host.map(|h| h.host), Some(HostRef::Face { .. }))) } else { None },
        )
        .collect();
    assert_eq!(hosts, [true, true], "{}", h.state().status.text);
}

#[test]
fn in_3d_a_ctrl_drag_keeps_the_host_with_the_box_off() {
    let mut h = app(SIGN);
    signs(&mut h);
    press(&mut h, "Default 3D View");
    h.state_mut().run("work_plane", json!({"name": "Other"})).expect("the plane");
    h.state_mut().keep_host = false;
    h.run();
    let (a, b) = (h.state().screen3([1500.0, 1500.0, 1000.0]), h.state().screen3([5500.0, 1500.0, 1000.0]));
    copy_drag(&mut h, a, b);
    assert_eq!(planes(&h), [Some("Raised".into()), Some("Raised".into())], "{}", h.state().status.text);
}

/// Two walls 2 m apart along y, the distance between them locked.
fn locked_walls() -> Harness<'static, BimApp> {
    let mut h = app("wall {\"points\": [[1000,0],[1000,2000]]}\nwall {\"points\": [[3000,0],[3000,2000]]}");
    let w = ids(&h, "wall");
    let d = h.state_mut().run("dimension", json!({"refs": [{"id": w[0]}, {"id": w[1]}], "at": [2000, 500]})).unwrap()["id"].clone();
    h.state_mut().run("dimension_constraint", json!({"id": d, "locked": [0]})).unwrap();
    h.run();
    h
}

#[test]
fn a_lock_to_a_wall_not_copied_comes_along_where_it_holds_and_else_is_dropped_and_said() {
    let mut h = locked_walls();
    let was = walls(&h);
    let (a, along) = (h.state().screen(P2(1000.0, 1000.0)), h.state().screen(P2(1000.0, 4500.0)));
    click_at(&mut h, a);
    copy_drag(&mut h, a, along);
    assert_eq!((walls(&h).len(), ids(&h, "dimension").len()), (3, 2), "{}", h.state().status.text);
    assert_eq!(h.state().selection, [*ids(&h, "wall").last().unwrap()], "the wall, not the lock that came along");
    assert!(!h.state().status.text.contains("dropped"), "{}", h.state().status.text);
    // Across, it would no longer hold.
    h.state_mut().selection = vec![ids(&h, "wall")[0]];
    let across = h.state().screen(P2(5500.0, 1000.0));
    copy_drag(&mut h, a, across);
    assert_eq!((walls(&h).len(), ids(&h, "dimension").len()), (4, 2));
    assert_eq!(h.state().status.text, "1 lock(s) to what wasn't copied no longer held and were dropped.");
    assert!(!h.state().status.error);
    assert_eq!(walls(&h)[..2], was[..], "no original moved");
}

/// Edge Align-locked to box A's east side, x 500.
fn aligned() -> Harness<'static, BimApp> {
    use super::family_drag_move::{A, A_LINE};
    let lock = format!(
        r#", {{"refs": [{{"plane": "{EDGE}"}}, {{"form": "{A}", "line": "{A_LINE}1"}}], "at": [700, 300, 0], "locked": [{{"segment": 0, "length": 0}}], "alignment": true}}"#
    );
    plan_of(&family_with(&lock).replace("[1000, -1500, 0], \"end\": [1000, 1500, 0]", "[500, -1500, 0], \"end\": [500, 1500, 0]"))
}

#[test]
fn a_familys_lock_to_what_isnt_copied_comes_along_where_it_holds_and_else_is_dropped_and_said() {
    let mut h = aligned();
    let (dims, before) = (family(&h).dimensions.len(), family(&h));
    pick(&mut h, &[Picked::Form(0)]);
    family_copy_drag(&mut h, [300.0, 300.0, 0.0], [0.0, -900.0, 0.0]);
    let f = family(&h);
    assert_eq!((f.forms.len(), f.dimensions.len()), (3, dims + 1), "{}", status(&h));
    let lock = f.dimensions.last().unwrap();
    assert!(lock.alignment && lock.refs.contains(&bimcraft_core::family::DimRef::Plane(g(EDGE))), "{lock:?}");
    assert!(lock.refs.iter().any(|r| r.names(f.forms[1].guid)), "of the copy: {lock:?}");
    assert_eq!(editor(&h).selection.items(), &[Picked::Form(1)], "the lock isn't selected");
    assert!(!status(&h).contains("dropped"), "{}", status(&h));
    // Across, dropped.
    pick(&mut h, &[Picked::Form(0)]);
    family_copy_drag(&mut h, [300.0, 300.0, 0.0], [1500.0, 0.0, 0.0]);
    assert_eq!((family(&h).forms.len(), family(&h).dimensions.len()), (4, dims + 1), "{}", status(&h));
    assert_eq!(status(&h), "1 lock(s) to what wasn't copied no longer held and were dropped.");
    assert_eq!((&family(&h).forms[0], &family(&h).planes), (&before.forms[0], &before.planes), "no original moved");
}

#[test]
fn a_familys_copy_goes_on_the_work_plane_with_keep_host_off() {
    // A box drawn on a plane 500 up, faced as Ref. Level is.
    let up = "fe450000-0000-4000-8000-000000000001";
    let script = family_with("")
        .replace(
            r#""ref_planes": ["#,
            &format!(r#""ref_planes": [{{"guid": "{up}", "name": "Up", "start": [0, 0, 500], "end": [1000, 0, 500], "up": [0, 1, 0]}}, "#),
        )
        .replacen(r#""from": 0, "to": 300"#, &format!(r#""host": {{"plane": "{up}"}}, "from": 0, "to": 300"#), 1);
    let mut h = plan_of(&script);
    assert_eq!(family(&h).forms[0].host, PlaneRef::Plane(g(up)), "{}", status(&h));
    pick(&mut h, &[Picked::Form(0)]);
    command(&mut h, "Copy");
    let click3 = |h: &mut Harness<BimApp>, y: f64| {
        let at = editor(h).views.screen_of([300.0, y, 0.0]).expect("the plan");
        click_at(h, at);
    };
    click3(&mut h, 300.0);
    click3(&mut h, 900.0);
    assert_eq!(family(&h).forms[1].host, PlaneRef::Plane(g(up)), "on to begin with: {}", status(&h));
    h.get_by_label("Keep host").click();
    h.run();
    click3(&mut h, 1400.0);
    let f = family(&h);
    assert_eq!((f.forms.len(), f.forms[2].host), (4, PlaneRef::Plane(REF_LEVEL)), "{}", status(&h));
    assert_eq!(f.forms[0].host, PlaneRef::Plane(g(up)), "the original stays on its own");
    // A Ctrl+drag stays on the host whatever the box says.
    ed(&mut h).views.modify = None;
    pick(&mut h, &[Picked::Form(0)]);
    family_copy_drag(&mut h, [300.0, 300.0, 0.0], [-1500.0, 0.0, 0.0]);
    assert_eq!(family(&h).forms[1].host, PlaneRef::Plane(g(up)), "{}", status(&h));
}

#[test]
fn a_familys_status_line_says_what_becomes_of_a_lock() {
    let mut h = plan();
    pick(&mut h, &[Picked::Form(0)]);
    let at = editor(&h).views.screen_of([300.0, 300.0, 0.0]).expect("the plan");
    h.hover_at(at);
    h.event(Event::ModifiersChanged(Modifiers::COMMAND));
    h.run();
    h.run();
    assert!(h.state().prompt().contains("(a lock to what isn't copied stays if it still holds)"), "{}", h.state().prompt());
}

#[test]
fn an_adaptive_copy_leaves_the_line_with_keep_host_off_and_on_says_where_there_is_no_place_for_it() {
    let mut h = super::adaptive_modelling::two_points();
    let on = {
        let d = h.state_mut().active_family_mut().unwrap().adaptive.as_mut().unwrap();
        let ends = [d.nodes[0].id.clone(), d.nodes[1].id.clone()];
        let line = d.add_chain(&ends, false).unwrap();
        d.add_hosted_point(&line, 0.25).unwrap()
    };
    h.run();
    let screen = |h: &Harness<BimApp>, p: [f64; 3]| h.state().active_family().unwrap().modeller.screen(p);
    let nodes = |h: &Harness<BimApp>| h.state().active_family().unwrap().adaptive.as_ref().unwrap().nodes.clone();
    let copy = |h: &mut Harness<BimApp>, to: [f64; 3]| {
        let m = &mut h.state_mut().active_family_mut().unwrap().modeller;
        (m.selection, m.tool) = (vec![on.clone()], Draw::Move { from: None, copy: true });
        h.run();
        for p in [[500.0, 0.0, 0.0], to] {
            let at = screen(h, p);
            click_at(h, at);
        }
        h.state_mut().active_family_mut().unwrap().modeller.tool = Draw::Modify;
        h.run();
    };
    let n = nodes(&h).len();
    // Square off the line, the copy's place on it is its original's: none is made, and why is said.
    copy(&mut h, [500.0, -900.0, 0.0]);
    assert_eq!(nodes(&h).len(), n);
    assert!(h.state().status.error && !h.state().status.text.is_empty(), "{}", h.state().status.text);
    h.state_mut().active_family_mut().unwrap().modeller.tool = Draw::Move { from: None, copy: true };
    h.run();
    h.get_by_label("Keep host").click();
    h.run();
    copy(&mut h, [500.0, -900.0, 0.0]);
    let made = nodes(&h);
    assert_eq!(made.len(), n + 1, "{}", h.state().status.text);
    let Operation::Point { host, .. } = &made[n].operation else { panic!("{:?}", made[n]) };
    assert!(matches!(host, Host::World { plane: Some(PlaneRef::Plane(p)), .. } if *p == REF_LEVEL), "{host:?}");
    // A Ctrl+drag keeps it on its line though the box is off: square off the line there is no place for it there.
    let m = &mut h.state_mut().active_family_mut().unwrap().modeller;
    (m.selection, m.tool) = (vec![on.clone()], Draw::Modify);
    h.run();
    assert!(!h.state().active_family().unwrap().modeller.keep_host, "the box is still off");
    let (a, b) = (screen(&h, [500.0, 0.0, 0.0]), screen(&h, [500.0, -900.0, 0.0]));
    copy_drag(&mut h, a, b);
    assert_eq!(nodes(&h).len(), n + 1, "{}", h.state().status.text);
}
