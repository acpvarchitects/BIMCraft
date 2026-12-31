//! Ctrl and a drag on an element of the project copy the selection to where it is let go, in a plan, a section or an elevation and
//! the 3D view: the originals stay, the copies are selected, one step to undo. Ctrl as the button comes up decides between a copy
//! and a move; Escape and a press as quick as a click make neither.
use super::*;

const CTRL: Modifiers = Modifiers::COMMAND;

/// A primary press at `a` with `mods` held, taken to `b` in steps, the button still down.
pub(super) fn press_to(h: &mut Harness<BimApp>, a: Pos2, b: Pos2, mods: Modifiers) {
    h.event(Event::ModifiersChanged(mods));
    h.hover_at(a);
    h.run();
    h.event(Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers: mods });
    h.run();
    for t in [0.25, 0.5, 0.75, 1.0] {
        h.hover_at(a + (b - a) * t);
        h.run();
    }
}

/// The button let go at `at` with `mods` held, which are let go after it.
pub(super) fn let_go(h: &mut Harness<BimApp>, at: Pos2, mods: Modifiers) {
    h.event(Event::ModifiersChanged(mods));
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: mods });
    h.run();
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run();
}

/// A drag from `a` to `b` with Ctrl held to the end.
pub(super) fn copy_drag(h: &mut Harness<BimApp>, a: Pos2, b: Pos2) {
    press_to(h, a, b, CTRL);
    let_go(h, b, CTRL);
}

/// Escape as a keyboard sends it with Ctrl held.
pub(super) fn escape(h: &mut Harness<BimApp>) {
    h.event(Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: CTRL });
    h.run();
}

fn at(h: &Harness<BimApp>, p: P2) -> Pos2 {
    h.state().screen(p)
}

fn columns(h: &Harness<BimApp>) -> Vec<P2> {
    let m = &h.state().session.model;
    let near = |v: f64| (v * 1e3).round() / 1e3 + 0.0;
    ids(h, "column")
        .into_iter()
        .filter_map(|id| match m.elements.get(id) {
            Some(Element::Column(c)) => Some(P2(near(c.at.0), near(c.at.1))),
            _ => None,
        })
        .collect()
}

fn steps(h: &Harness<BimApp>) -> usize {
    h.state().session.history().len()
}

const A: P2 = P2(2000.0, 3000.0);
const B: P2 = P2(6000.0, 3000.0);

#[test]
fn ctrl_and_a_drag_in_a_plan_copy_the_selection_in_one_step_and_select_the_copy() {
    let mut h = app(COLUMNS);
    click(&mut h, A);
    let n = steps(&h);
    // The status bar says so over what is selected, and what letting go does while it is dragged.
    h.event(Event::ModifiersChanged(CTRL));
    h.hover_at(at(&h, A));
    h.run();
    h.run();
    assert_eq!(h.state().prompt(), "Ctrl+drag to copy the selection; release Ctrl to move it instead.");
    let (a, b) = (at(&h, A), at(&h, P2(2000.0, 5000.0)));
    press_to(&mut h, a, b, CTRL);
    assert_eq!(h.state().prompt(), "Release to place the copies; release Ctrl first to move instead; Esc cancels.");
    assert_eq!((columns(&h).len(), steps(&h)), (2, n), "nothing until it is let go");
    let_go(&mut h, b, CTRL);
    assert_eq!(columns(&h), [A, B, P2(2000.0, 5000.0)], "{}", h.state().status.text);
    assert_eq!(h.state().selection, [ids(&h, "column")[2]], "the copy is selected");
    assert_eq!(steps(&h), n + 1);
    h.state_mut().run("undo", json!({}));
    h.run();
    assert_eq!(columns(&h), [A, B]);
}

#[test]
fn ctrl_as_the_button_comes_up_decides_between_a_copy_and_a_move_in_a_plan() {
    let mut h = app(COLUMNS);
    let (a, b) = (at(&h, A), at(&h, P2(2000.0, 5000.0)));
    press_to(&mut h, a, b, CTRL);
    let_go(&mut h, b, Modifiers::NONE);
    assert_eq!(columns(&h), [P2(2000.0, 5000.0), B], "let go before the button, it moves");
    // Pressed after the drag began, it copies.
    let (a, b) = (at(&h, B), at(&h, P2(6000.0, 5000.0)));
    press_to(&mut h, a, b, Modifiers::NONE);
    let_go(&mut h, b, CTRL);
    assert_eq!(columns(&h), [P2(2000.0, 5000.0), B, P2(6000.0, 5000.0)]);
}

#[test]
fn a_ctrl_drag_from_an_element_not_selected_adds_it_and_copies_both() {
    let mut h = app(COLUMNS);
    click(&mut h, A);
    let (a, b) = (at(&h, B), at(&h, P2(6000.0, 5000.0)));
    copy_drag(&mut h, a, b);
    assert_eq!(columns(&h), [A, B, P2(2000.0, 5000.0), P2(6000.0, 5000.0)]);
    assert_eq!(h.state().selection.len(), 2);
}

#[test]
fn escape_gives_a_plans_copy_drag_up_and_brings_the_selection_back() {
    let mut h = app(COLUMNS);
    click(&mut h, A);
    let (first, n) = (ids(&h, "column")[0], steps(&h));
    let (a, b) = (at(&h, B), at(&h, P2(6000.0, 5000.0)));
    press_to(&mut h, a, b, CTRL);
    assert_eq!(h.state().selection.len(), 2);
    escape(&mut h);
    assert_eq!(h.state().selection, [first]);
    let_go(&mut h, b, CTRL);
    assert_eq!((columns(&h), steps(&h)), (vec![A, B], n));
    assert_eq!(h.state().selection, [first], "letting go after it does nothing");
}

#[test]
fn a_copy_snaps_to_the_originals_and_a_drag_back_where_it_began_makes_none() {
    let mut h = app(r#"wall {"points": [[0,0],[6000,0]]}"#);
    let w = ids(&h, "wall")[0];
    click(&mut h, P2(3000.0, 0.0));
    let n = steps(&h);
    // From one end to the other, within a snap of it: a copy starts where the original ends.
    let (a, b) = (at(&h, P2(1500.0, 0.0)), at(&h, P2(1500.0, 3000.0)));
    press_to(&mut h, a, b, CTRL);
    h.hover_at(a);
    h.run();
    let_go(&mut h, a, CTRL);
    assert_eq!((walls(&h).len(), steps(&h)), (1, n), "back where it began");
    assert_eq!(h.state().selection, [w]);
    let base = at(&h, P2(1500.0, 0.0));
    let end = at(&h, P2(6000.0, 0.0)) + vec2(3.0, 0.0);
    press_to(&mut h, base, end, CTRL);
    let_go(&mut h, end, CTRL);
    let made = walls(&h);
    assert_eq!(made.len(), 2, "{}", h.state().status.text);
    assert_eq!(made[0], (P2(0.0, 0.0), P2(6000.0, 0.0)), "the original stays");
    assert!((made[1].0.0 - 4500.0).abs() < 1.0, "the pointer landed on the original's end: {made:?}");
}

#[test]
fn a_copied_walls_door_comes_and_the_lock_between_two_walls_is_the_copies_own_and_not_selected() {
    let mut h = app("wall {\"points\": [[0,0],[0,4000]]}\nwall {\"points\": [[2000,0],[2000,4000]]}\ndoor {\"at\": [0, 1000]}");
    let w = ids(&h, "wall");
    let d = h.state_mut().run("dimension", json!({"refs": [{"id": w[0]}, {"id": w[1]}], "at": [1000, -1000]})).unwrap()["id"].clone();
    h.state_mut().run("dimension_constraint", json!({"id": d, "locked": [0]})).unwrap();
    h.run();
    h.state_mut().selection = w.clone();
    h.run();
    let (a, b) = (at(&h, P2(2000.0, 3000.0)), at(&h, P2(6000.0, 3000.0)));
    copy_drag(&mut h, a, b);
    let app = h.state();
    let m = &app.session.model;
    assert_eq!((ids(&h, "wall").len(), ids(&h, "door").len()), (4, 2), "{}", app.status.text);
    let dims = ids(&h, "dimension");
    assert_eq!(dims.len(), 2, "its lock came");
    let Some(Element::Dimension(lock)) = m.elements.get(dims[1]) else { panic!() };
    let copies: Vec<Guid> = ids(&h, "wall")[2..].iter().map(|id| m.guid(*id)).collect();
    assert!(lock.locked.len() == 1 && lock.refs.iter().all(|r| copies.contains(&r.id)), "{lock:?}");
    assert!(!app.selection.contains(&dims[1]), "what came along isn't selected: {:?}", app.selection);
    assert!(ids(&h, "wall")[2..].iter().all(|id| app.selection.contains(id)));
    let (s, e) = walls(&h)[0];
    assert_eq!((s, e), (P2(0.0, 0.0), P2(0.0, 4000.0)));
}

#[test]
fn a_quick_ctrl_press_on_an_element_only_adds_it() {
    let mut h = app_at(COLUMNS, 0.05);
    click(&mut h, A);
    let n = steps(&h);
    let on = at(&h, B);
    flick(&mut h, on, on + vec2(90.0, 50.0), CTRL);
    assert_eq!((h.state().selection.len(), columns(&h).len(), steps(&h)), (2, 2, n));
}

const HIGH: &str = r#"wall {"points": [[0,0],[8000,0]], "height": 3000}
window {"at": [2000, 0], "sill": 900}
section {"name": "Side", "start": [-1000, -3000], "end": [9000, -3000]}
detail_line {"view": "Side", "start": [500, 4000], "end": [2500, 4000]}"#;

fn side(h: &mut Harness<BimApp>) -> Id {
    let id = ids(h, "section")[0];
    h.state_mut().open_sheet(Sheet::Section(id));
    for _ in 0..4 {
        h.run();
    }
    id
}

fn line_ends(h: &Harness<BimApp>, id: Id) -> (P2, P2) {
    match h.state().session.model.elements.get(id) {
        Some(Element::DetailLine(l)) => (l.curve.start(), l.curve.end()),
        _ => panic!(),
    }
}

fn window_at(h: &Harness<BimApp>, id: Id) -> (f64, f64) {
    match h.state().session.model.elements.get(id) {
        Some(Element::Window(w)) => (w.offset, w.sill),
        _ => panic!(),
    }
}

#[test]
fn a_section_copies_by_ctrl_and_a_drag_along_and_up_and_moves_when_ctrl_is_let_go_first() {
    let mut h = app(HIGH);
    side(&mut h);
    // The section starts at x -1000: the window's middle is 3000 along.
    let on = at(&h, P2(3000.0, 1500.0));
    let to = at(&h, P2(6000.0, 1500.0));
    let n = steps(&h);
    let w = ids(&h, "window")[0];
    let was = window_at(&h, w);
    h.event(Event::ModifiersChanged(Modifiers { shift: true, ..CTRL }));
    press_to(&mut h, on, to, Modifiers { shift: true, ..CTRL });
    assert_eq!(h.state().prompt(), "Release to place the copies; release Ctrl first to move instead; Esc cancels.");
    let_go(&mut h, to, Modifiers { shift: true, ..CTRL });
    let windows = ids(&h, "window");
    assert_eq!(windows.len(), 2, "{}", h.state().status.text);
    let made = window_at(&h, windows[1]);
    assert!((made.0 - was.0 - 3000.0).abs() < 150.0 && made.1 == was.1, "square to its base: {was:?} {made:?}");
    assert_eq!(window_at(&h, w), was, "the original stays");
    assert_eq!((h.state().selection.clone(), steps(&h)), (vec![windows[1]], n + 1));
    // Ctrl let go before the button: the copy itself is moved.
    let from = at(&h, P2(made.0 + 1000.0, 1500.0));
    let to = from - vec2(0.0, 40.0);
    press_to(&mut h, from, to, CTRL);
    let_go(&mut h, to, Modifiers::NONE);
    assert_eq!(ids(&h, "window").len(), 2);
    assert!(window_at(&h, windows[1]).1 > made.1, "{}", h.state().status.text);
}

#[test]
fn a_sections_own_line_is_copied_in_the_sections_coordinates() {
    let mut h = app(HIGH);
    side(&mut h);
    let line = ids(&h, "line")[0];
    let was = line_ends(&h, line);
    let (a, b) = (at(&h, P2(1500.0, 4000.0)), at(&h, P2(1500.0, 5000.0)));
    copy_drag(&mut h, a, b);
    let lines = ids(&h, "line");
    assert_eq!(lines.len(), 2, "{}", h.state().status.text);
    let made = line_ends(&h, lines[1]);
    assert_eq!(line_ends(&h, line), was);
    assert!((made.0.1 - 5000.0).abs() < 60.0 && (made.0.0 - was.0.0).abs() < 60.0, "{made:?}");
    // The Copy tool copies it so too.
    h.state_mut().selection = vec![line];
    h.state_mut().set_tool(Tool::Copy(None));
    h.run();
    click(&mut h, P2(500.0, 4000.0));
    click(&mut h, P2(500.0, 3600.0));
    let copy = *ids(&h, "line").last().unwrap();
    assert_eq!(line_ends(&h, copy), (P2(500.0, 3600.0), P2(2500.0, 3600.0)), "{}", h.state().status.text);
}

#[test]
fn escape_gives_a_sections_copy_drag_up_and_from_empty_space_ctrl_still_boxes() {
    let mut h = app(HIGH);
    side(&mut h);
    let n = steps(&h);
    let (a, b) = (at(&h, P2(3000.0, 1500.0)), at(&h, P2(6000.0, 1500.0)));
    press_to(&mut h, a, b, CTRL);
    assert_eq!(h.state().selection.len(), 1);
    escape(&mut h);
    assert!(h.state().selection.is_empty() && h.state().copy_drag.is_none());
    let_go(&mut h, b, CTRL);
    assert_eq!((ids(&h, "window").len(), steps(&h)), (1, n));
    // A box from above the wall round the detail line adds it.
    h.state_mut().selection = ids(&h, "window");
    h.run();
    let (a, b) = (at(&h, P2(300.0, 4400.0)), at(&h, P2(2800.0, 3600.0)));
    copy_drag(&mut h, a, b);
    assert_eq!(h.state().selection, [ids(&h, "window")[0], ids(&h, "line")[0]]);
    assert_eq!(steps(&h), n);
}

const TWO: &str = r#"wall {"points": [[0,0],[8000,0]], "height": 3000}
wall {"points": [[0,3000],[8000,3000]], "height": 3000}"#;

#[test]
fn ctrl_and_a_drag_in_the_3d_view_copy_what_they_begin_on_with_the_selection() {
    let mut h = app(TWO);
    press(&mut h, "Default 3D View");
    let w = ids(&h, "wall");
    let on = |h: &Harness<BimApp>, x: f64, y: f64| h.state().screen3([x, y, 1500.0]);
    let n = steps(&h);
    let (a, b) = (on(&h, 4000.0, -100.0), on(&h, 4000.0, -3100.0));
    press_to(&mut h, a, b, CTRL);
    assert_eq!(h.state().selection, [w[0]], "{}", h.state().status.text);
    assert_eq!(h.state().prompt(), "Release to place the copies; release Ctrl first to move instead; Esc cancels.");
    let cam = h.state().orbit.camera;
    let_go(&mut h, b, CTRL);
    assert_eq!(h.state().orbit.camera, cam, "the view stays");
    let made = walls(&h);
    assert_eq!(made.len(), 3, "{}", h.state().status.text);
    assert_eq!(made[..2], [(P2(0.0, 0.0), P2(8000.0, 0.0)), (P2(0.0, 3000.0), P2(8000.0, 3000.0))]);
    assert!((made[2].0.1 + 3000.0).abs() < 200.0 && made[2].0.0.abs() < 200.0, "{made:?}");
    assert_eq!((h.state().selection.clone(), steps(&h)), (vec![ids(&h, "wall")[2]], n + 1));
    h.state_mut().run("undo", json!({}));
    h.run();
    assert_eq!(walls(&h).len(), 2);
}

#[test]
fn in_3d_ctrl_let_go_first_moves_and_escape_gives_it_up() {
    let mut h = app(TWO);
    press(&mut h, "Default 3D View");
    let on = |h: &Harness<BimApp>, y: f64| h.state().screen3([4000.0, y, 1500.0]);
    let n = steps(&h);
    let (a, b) = (on(&h, -100.0), on(&h, -3100.0));
    press_to(&mut h, a, b, CTRL);
    escape(&mut h);
    let_go(&mut h, b, CTRL);
    assert_eq!((walls(&h).len(), steps(&h)), (2, n));
    assert!(h.state().selection.is_empty());
    press_to(&mut h, a, b, CTRL);
    let_go(&mut h, b, Modifiers::NONE);
    let made = walls(&h);
    assert_eq!(made.len(), 2);
    assert!((made[0].0.1 + 3000.0).abs() < 200.0, "{made:?} {}", h.state().status.text);
}

#[test]
fn a_ctrl_press_held_still_copies_nothing_though_the_hand_drifts() {
    let mut h = app(COLUMNS);
    click(&mut h, A);
    let (first, n) = (h.state().selection.clone(), steps(&h));
    // Off what a point snaps to, so the shift isn't none anyway; Ctrl let go with the button and just before it.
    for last in [CTRL, Modifiers::NONE] {
        let a = at(&h, B) + vec2(1.5, 0.5);
        press_to(&mut h, a, a + vec2(4.0, 3.0), CTRL);
        for _ in 0..6 {
            h.run();
        }
        let_go(&mut h, a + vec2(4.0, 3.0), last);
        assert_eq!((columns(&h), steps(&h)), (vec![A, B], n), "{}", h.state().status.text);
        assert_eq!(h.state().selection, first, "the selection comes back");
    }
    // In the 3D view too.
    let mut h = app(TWO);
    press(&mut h, "Default 3D View");
    let n = steps(&h);
    let a = h.state().screen3([4000.0, -100.0, 1500.0]);
    press_to(&mut h, a, a + vec2(3.0, 0.0), CTRL);
    for _ in 0..6 {
        h.run();
    }
    let_go(&mut h, a + vec2(3.0, 0.0), CTRL);
    assert_eq!((walls(&h).len(), steps(&h)), (2, n));
}

#[test]
fn a_ctrl_drag_from_a_linked_models_wall_in_3d_copies_nothing() {
    let mut s = Session::new();
    s.script(r#"wall {"points": [[0,0],[8000,0]], "height": 3000}"#).unwrap();
    let path = std::env::temp_dir().join(format!("bimcraft-ui-copy-link-{}.bimcraft", std::process::id()));
    s.execute("save", &json!({"path": path})).unwrap();
    let mut h = app(r#"wall {"points": [[0,6000],[8000,6000]], "height": 3000}"#);
    h.state_mut().link_path(&path);
    h.run();
    let _ = std::fs::remove_file(&path);
    press(&mut h, "Default 3D View");
    let own = ids(&h, "wall");
    h.state_mut().selection = own.clone();
    h.run();
    let on = |h: &Harness<BimApp>, y: f64| h.state().screen3([4000.0, y, 1500.0]);
    let (a, b) = (on(&h, -100.0), on(&h, -3100.0));
    let n = steps(&h);
    press_to(&mut h, a, b, CTRL);
    assert!(h.state().copy_drag.is_none(), "a linked wall isn't the project's to copy");
    let_go(&mut h, b, CTRL);
    assert_eq!((walls(&h).len(), steps(&h)), (1, n), "{}", h.state().status.text);
}

#[test]
fn in_edit_group_a_ctrl_drag_from_outside_the_group_copies_nothing() {
    let mut h = app(&format!("{COLUMNS}\ncolumn {{\"at\": [2000, 7000]}}"));
    let all = ids(&h, "column");
    let made = h.state_mut().run("create_group", json!({"ids": [all[0], all[1]]}));
    assert!(made.is_some(), "{}", h.state().status.text);
    h.state_mut().selection = ids(&h, "modelgroup");
    h.state_mut().tab = crate::Tab::Modify;
    h.run();
    press(&mut h, "Edit Group");
    click(&mut h, A);
    assert_eq!(h.state().selection, [all[0]]);
    let n = columns(&h).len();
    let (a, b) = (at(&h, P2(2000.0, 7000.0)), at(&h, P2(4000.0, 8500.0)));
    press_to(&mut h, a, b, CTRL);
    assert!(!h.state().selection_dragged(), "a box, as from empty space");
    let_go(&mut h, b, CTRL);
    assert_eq!(columns(&h).len(), n);
}

#[test]
fn a_detail_group_is_copied_up_in_a_section() {
    let mut h = app(HIGH);
    side(&mut h);
    let line = ids(&h, "line")[0];
    let made = h.state_mut().run("create_group", json!({"ids": [line]}));
    assert!(made.is_some(), "{}", h.state().status.text);
    h.run();
    let n = ids(&h, "line").len();
    let (a, b) = (at(&h, P2(1500.0, 4000.0)), at(&h, P2(1500.0, 5000.0)));
    copy_drag(&mut h, a, b);
    let lines = ids(&h, "line");
    assert_eq!(lines.len(), n + 1, "{}", h.state().status.text);
    let copy = line_ends(&h, *lines.last().unwrap());
    assert!((copy.0.1 - 5000.0).abs() < 60.0, "{copy:?}");
}

#[test]
fn a_copy_drag_ends_with_the_view_it_is_in_and_escape_then_brings_nothing_back() {
    let mut h = app(COLUMNS);
    click(&mut h, A);
    let first = h.state().selection.clone();
    let (a, b) = (at(&h, B), at(&h, P2(6000.0, 5000.0)));
    press_to(&mut h, a, b, CTRL);
    assert!(h.state().selection_dragged());
    let plan = h.state().sheet;
    h.state_mut().open_sheet(Sheet::View3D);
    assert!(!h.state().selection_dragged());
    assert_eq!(h.state().selection, first);
    let_go(&mut h, b, CTRL);
    h.state_mut().open_sheet(plan);
    h.run();
    let second = ids(&h, "column")[1];
    h.state_mut().selection = vec![second];
    escape(&mut h);
    assert_ne!(h.state().selection, first);
    assert_eq!(columns(&h), [A, B]);
}

#[test]
fn escape_with_ctrl_gives_a_drag_up_where_only_the_key_says_ctrl_is_held() {
    // As a key passed on from a view floated in a window of its own: the main window doesn't know of the Ctrl.
    let mut h = app(COLUMNS);
    let (a, b) = (at(&h, B), at(&h, P2(6000.0, 5000.0)));
    press_to(&mut h, a, b, CTRL);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    escape(&mut h);
    assert!(!h.state().selection_dragged());
    let_go(&mut h, b, CTRL);
    assert_eq!(columns(&h), [A, B]);
}
