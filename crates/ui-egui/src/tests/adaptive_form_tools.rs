//! Forms test campaign (adaptive_form_tools): written by the campaign's agents.
//!
//! The window's form tools driven as a user drives them, in the Rev profile: the families are built in code (reference points
//! and the lines between them, as Point Element and Line make them), the curves are picked in the modelling view by a click,
//! Ctrl and a click, or a box, in different orders, and each Forms panel button (Extrusion, Patch, Loft, Sweep, Revolve, Swept
//! Blend) is pressed with them selected, or picked up first and its curves picked after, ended by Enter or Finish or left by
//! Escape. Each test names the behaviour it expects: Revit's, or what `docs/areas/adaptive-families.md` promises. What the
//! status bar and the view say when a form can't be made, Undo and Redo after a form, a form whose points are dragged after,
//! and the forms of a family that isn't adaptive, sketched, are tried as well. So are forms of loops built as a user built his:
//! placement points, two points over each on its XY plane, and loops of splines of two points each through them.
//!
//! Revit has one Create Form for an adaptive family; a button for each form is the code's own choice (the docs' Forms panel),
//! so no test looks for a Create Form button. The core's `create_form_in` is called from the window's selection in
//! `adaptive_loft_repro`.

use super::*;
use crate::adaptive_view::{Draw, Form};
use bimcraft_core::adaptive::{
    Appearance, Definition, Evaluated, Evaluation, Frame, Host, Mesh, Node, Operation, OrientsTo, Picked, Plane, Transform,
};
use bimcraft_core::family::{Category, Expr};
use bimcraft_core::view3d::P3;

// ---------- families built in code ----------

/// A square on Ref. Level, 2000 by 1500.
const BASE: [P3; 4] = [[0., 0., 0.], [2000., 0., 0.], [2000., 1500., 0.], [0., 1500., 0.]];
/// A smaller square 1500 up, over the middle of `BASE`.
const MIDDLE: [P3; 4] = [[250., 250., 1500.], [1750., 250., 1500.], [1750., 1250., 1500.], [250., 1250., 1500.]];
/// `BASE` again, 3000 up.
const TOP: [P3; 4] = [[0., 0., 3000.], [2000., 0., 3000.], [2000., 1500., 3000.], [0., 1500., 3000.]];
/// A triangle 1500 up, over `BASE`.
const TRIANGLE: [P3; 3] = [[200., 200., 1500.], [1800., 200., 1500.], [1000., 1300., 1500.]];

/// Reference points at `corners` and a line from each to the next, round: the lines' ids, in the order they run.
fn lines_round(d: &mut Definition, corners: &[P3]) -> Vec<String> {
    let points: Vec<String> = corners.iter().map(|c| d.add_point(*c)).collect();
    (0..points.len()).map(|k| d.add_chain(&[points[k].clone(), points[(k + 1) % points.len()].clone()], false).unwrap()).collect()
}

/// Reference points at `a` and `b` and the line between them: its id.
fn line(d: &mut Definition, a: P3, b: P3) -> String {
    let (a, b) = (d.add_point(a), d.add_point(b));
    d.add_chain(&[a, b], false).unwrap()
}

/// The id of the reference point at `at`.
fn point_at(d: &Definition, at: P3) -> String {
    let r = d.evaluate(&Default::default(), &d.preview);
    r.order
        .iter()
        .find(|id| r.origin(id).is_some_and(|o| (0..3).all(|i| (o[i] - at[i]).abs() < 1e-6)))
        .cloned()
        .unwrap_or_else(|| panic!("no point at {at:?}"))
}

/// Three loops of four lines each, stacked: `BASE`, `MIDDLE` and `TOP`.
fn three_loops() -> (Definition, [Vec<String>; 3]) {
    let mut d = Definition::default();
    let loops = [lines_round(&mut d, &BASE), lines_round(&mut d, &MIDDLE), lines_round(&mut d, &TOP)];
    (d, loops)
}

/// `BASE` alone, a loop of four lines.
fn one_loop() -> (Definition, Vec<String>) {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &BASE);
    (d, l)
}

/// The section of a sweep, square to its rail: 600 across and 600 up round the rail's start, on Center (Left/Right).
const SECTION: [P3; 4] = [[0., -300., 200.], [0., 300., 200.], [0., 300., 800.], [0., -300., 800.]];
/// A second section, 500 across, at the rail's end.
const END_SECTION: [P3; 4] = [[2000., -250., 250.], [2000., 250., 250.], [2000., 250., 750.], [2000., -250., 750.]];

/// A rail 500 up from x 0 to 2000, and `SECTION` round its start: the rail's id and the section's.
fn rail_and_section() -> (Definition, String, Vec<String>) {
    let mut d = Definition::default();
    let rail = line(&mut d, [0., 0., 500.], [2000., 0., 500.]);
    let section = lines_round(&mut d, &SECTION);
    (d, rail, section)
}

/// The profile of a revolve, a square 500 by 600 on Center (Front/Back), and its axis, the vertical line through the origin:
/// the profile's ids and the axis's.
fn profile_and_axis() -> (Definition, Vec<String>, String) {
    let mut d = Definition::default();
    let axis = line(&mut d, [0., 0., 0.], [0., 0., 1500.]);
    let profile = lines_round(&mut d, &[[500., 0., 200.], [1000., 0., 200.], [1000., 0., 800.], [500., 0., 800.]]);
    (d, profile, axis)
}

// ---------- the window ----------

/// The app in the Rev profile, a new generic family made adaptive and open on `d`, in a window wide enough for the view.
fn opened(d: Definition) -> Harness<'static, BimApp> {
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    h.state_mut().new_family(Category::Generic);
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.adaptive = Some(d);
    }
    h.run();
    assert!(h.state().active_family().and_then(|e| e.modeller.camera).is_some(), "the view is drawn");
    h
}

fn definition(h: &Harness<BimApp>) -> Definition {
    h.state().active_family().and_then(|e| e.adaptive.clone()).expect("an adaptive family in the editor")
}

/// The family as its view evaluates it: with its type's values, on the project's axes.
fn evaluation(h: &Harness<BimApp>) -> Evaluation {
    let ed = h.state().active_family().expect("the family's document");
    let d = ed.adaptive.as_ref().expect("an adaptive family");
    d.evaluate_in(&ed.values(), &d.preview, ed.project())
}

fn selected(h: &Harness<BimApp>) -> Vec<String> {
    h.state().active_family().map(|e| e.modeller.selection.clone()).unwrap_or_default()
}

fn tool_in_hand(h: &Harness<BimApp>) -> Draw {
    h.state().active_family().map(|e| e.modeller.tool.clone()).unwrap_or_default()
}

/// What the tool of the Forms panel in hand holds: the rail, or Revolve's profile, once taken.
fn holds(h: &Harness<BimApp>) -> Option<Vec<String>> {
    match tool_in_hand(h) {
        Draw::Form { first, .. } => first,
        other => panic!("no tool of the Forms panel in hand: {other:?}"),
    }
}

/// What the window says: the status over the view, and what the status bar asks for.
fn said(h: &Harness<BimApp>) -> String {
    let status = &h.state().status;
    format!("error {}, {:?}; the status bar asks {:?}", status.error, status.text, h.state().family_prompt())
}

/// What the status bar asks for.
fn asks(h: &Harness<BimApp>) -> &'static str {
    h.state().family_prompt().unwrap_or_default()
}

/// Where model point `p` is on screen in the modelling view.
fn screen(h: &Harness<BimApp>, p: P3) -> Pos2 {
    h.state().active_family().unwrap().modeller.screen(p)
}

/// A click on screen at `pos` holding `modifiers`.
fn click_screen(h: &mut Harness<BimApp>, pos: Pos2, modifiers: Modifiers) {
    h.hover_at(pos);
    h.run();
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers });
    }
    h.run();
}

/// A place a fraction `f` of the way along samples `s`.
fn along(s: &[P3], f: f64) -> P3 {
    let x = f * (s.len() - 1) as f64;
    let k = (x.floor() as usize).min(s.len() - 2);
    let u = x - k as f64;
    std::array::from_fn(|i| s[k][i] + u * (s[k + 1][i] - s[k][i]))
}

/// A click on curve `id` holding `modifiers`, at a place along it where the view, as it stands, takes that curve: a tool of the
/// Forms panel takes only curves, Modify a point within reach first.
fn click_curve(h: &mut Harness<BimApp>, id: &str, modifiers: Modifiers) {
    let r = evaluation(h);
    let (cam, rect, curves) = {
        let m = &h.state().active_family().unwrap().modeller;
        (m.camera.expect("the view is drawn"), m.rect, matches!(m.tool, Draw::Form { .. }))
    };
    let Some(Evaluated::Curve { curve }) = r.values.get(id) else { panic!("`{id}` is no curve") };
    let s = curve.samples();
    let project = |p: P3| {
        let (x, y, z) = cam.project(p);
        (x.is_finite() && y.is_finite()).then_some((x, y, z))
    };
    for f in [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8] {
        let (x, y, _) = cam.project(along(&s, f));
        let first = r.pick_all(&project, (x, y)).into_iter().find(|hit| !curves || matches!(hit, Picked::Curve(..)));
        if first.as_ref().map(Picked::id) == Some(id) {
            click_screen(h, rect.min + vec2(x as f32, y as f32), modifiers);
            return;
        }
    }
    panic!("no place along `{id}` where a click takes it");
}

/// A click on each of curves `ids`, in turn, holding `modifiers`.
fn click_curves(h: &mut Harness<BimApp>, ids: &[String], modifiers: Modifiers) {
    for id in ids {
        click_curve(h, id, modifiers);
    }
}

/// Curves `ids` selected with Modify, in their order: the first clicked, the others added with Ctrl.
fn select(h: &mut Harness<BimApp>, ids: &[String]) {
    assert_eq!(tool_in_hand(h), Draw::Modify);
    click_curves(h, &ids[..1], Modifiers::NONE);
    click_curves(h, &ids[1..], Modifiers::CTRL);
    assert_eq!(selected(h), ids, "each click takes its curve");
}

/// A button of the family document's ribbon, as a user finds it: on the tab in front, else on the Create tab; the topmost of
/// the name (the title bar's Undo and Redo among them).
fn ribbon(h: &mut Harness<BimApp>, label: &str) {
    let topmost = |h: &Harness<BimApp>, label: &str| {
        h.query_all_by_label(label).map(|n| n.rect().center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no {label}"))
    };
    if h.query_all_by_label(label).next().is_none() {
        let tab = topmost(h, "Create");
        click_at(h, tab);
    }
    let at = topmost(h, label);
    click_at(h, at);
}

/// A drag on screen from `a` to `b` with the primary button, holding nothing.
fn drag(h: &mut Harness<BimApp>, a: Pos2, b: Pos2) {
    h.hover_at(a);
    h.run();
    h.event(Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run();
    for t in [0.25, 0.5, 0.75, 1.0] {
        h.hover_at(a + (b - a) * t);
        h.run();
    }
    h.event(Event::PointerButton { pos: b, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run();
}

/// Point `id` dragged in the view with Modify, from where it is to `to` at its own height: a drag of a point moves it parallel
/// to the work plane, the level.
fn drag_point(h: &mut Harness<BimApp>, id: &str, to: P3) {
    assert_eq!(tool_in_hand(h), Draw::Modify);
    let from = evaluation(h).origin(id).expect("a point");
    assert!((from[2] - to[2]).abs() < 1e-9, "a drag keeps the point's height");
    let (a, b) = (screen(h, from), screen(h, to));
    drag(h, a, b);
}

/// The screen box round model points `corners`, `margin` points out.
fn screen_box(h: &Harness<BimApp>, corners: &[P3], margin: f32) -> (Pos2, Pos2) {
    let on: Vec<Pos2> = corners.iter().map(|c| screen(h, *c)).collect();
    let lo = on.iter().fold(Pos2::new(f32::MAX, f32::MAX), |a, p| a.min(*p));
    let hi = on.iter().fold(Pos2::new(f32::MIN, f32::MIN), |a, p| a.max(*p));
    (lo - vec2(margin, margin), hi + vec2(margin, margin))
}

/// The form made last and its mesh as the view shows it, if one more element than `before` was made; or what the window said.
fn made(h: &Harness<BimApp>, before: &Definition) -> Result<(Node, Mesh), String> {
    let d = definition(h);
    if d.nodes.len() != before.nodes.len() + 1 {
        return Err(format!("{} elements made; {}", d.nodes.len() as i64 - before.nodes.len() as i64, said(h)));
    }
    let form = d.nodes.last().cloned().ok_or("no element")?;
    form_mesh(h, &form.id).map(|m| (form, m))
}

/// Form `id` as the view shows it, or why it isn't one.
fn form_mesh(h: &Harness<BimApp>, id: &str) -> Result<Mesh, String> {
    let r = evaluation(h);
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => Ok(mesh.clone()),
        other => Err(format!("`{id}` is no form: {other:?} {:?}; {}", r.diagnostics, said(h))),
    }
}

/// The ids of each profile of loft `form`, in order.
fn profiles(form: &Node) -> Vec<Vec<String>> {
    match &form.operation {
        Operation::Loft { profiles } => profiles.iter().map(|c| c.ids().to_vec()).collect(),
        other => panic!("`{}` is no loft: {other:?}", form.id),
    }
}

/// Whether mesh `m` has a vertex within 0.5 mm of `p`.
fn has_vertex(m: &Mesh, p: P3) -> bool {
    m.vertices.iter().any(|v| (0..3).all(|i| (v[i] - p[i]).abs() < 0.5))
}

/// How far mesh `m` reaches up: its highest vertex less its lowest.
fn height(m: &Mesh) -> f64 {
    let (lo, hi) = m.vertices.iter().fold((f64::MAX, f64::MIN), |(l, u), v| (l.min(v[2]), u.max(v[2])));
    hi - lo
}

/// A form refused as Revit refuses one: nothing changed, and the reason shown over the view.
fn assert_refused_with_reason_shown(h: &Harness<BimApp>, before: &Definition) {
    assert_eq!(&definition(h), before, "nothing made: {}", said(h));
    let (error, text) = (h.state().status.error, h.state().status.text.clone());
    assert!(error && !text.trim().is_empty(), "nothing made and nothing said: {}", said(h));
    assert!(h.query_by_label_contains(&text).is_some(), "the reason is shown in the window: {text}");
}

/// The form made, as the docs promise: selected, the tool put down, no error said.
fn assert_made_and_selected(h: &Harness<BimApp>, form: &Node) {
    assert_eq!(selected(h), vec![form.id.clone()], "the form made is selected");
    assert_eq!(tool_in_hand(h), Draw::Modify, "the tool put down");
    assert!(!h.state().status.error, "{}", said(h));
}

// ---------- Extrusion ----------

#[test]
fn extrusion_of_a_loop_of_four_lines_clicked_and_ctrl_clicked_out_of_order_is_one_closed_solid_as_deep_as_the_options_bar_says() {
    let (d, l) = one_loop();
    let mut h = opened(d);
    // Picked out of the order they run: 3, 1, 4, 2.
    let order = vec![l[2].clone(), l[0].clone(), l[3].clone(), l[1].clone()];
    select(&mut h, &order);
    let before = definition(&h);
    ribbon(&mut h, "Extrusion");
    let (form, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no extrusion: {e}"));
    assert!(matches!(&form.operation, Operation::Extrude { chain, .. } if chain.ids() == order.as_slice()), "{:?}", form.operation);
    assert!(mesh.closed, "a closed solid");
    let depth = h.state().active_family().unwrap().modeller.depth;
    assert!((height(&mesh) - depth).abs() < 0.01, "{} deep, the Options Bar's {depth}", height(&mesh));
    assert_made_and_selected(&h, &form);
}

#[test]
fn extrusion_picked_up_first_takes_the_curves_clicked_after_and_enter_makes_the_solid() {
    let (d, l) = one_loop();
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Extrusion");
    assert_eq!(tool_in_hand(&h), Draw::Form { form: Form::Extrusion, void: false, first: None });
    assert_eq!(asks(&h), "Select the curves, then press Enter or Finish; Escape cancels.");
    assert_eq!(definition(&h), before, "nothing made before the curves are picked");
    click_curves(&mut h, &l, Modifiers::NONE);
    assert_eq!(selected(&h), l);
    key(&mut h, Key::Enter);
    let (form, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no extrusion: {e}"));
    assert!(mesh.closed, "a closed solid");
    assert_made_and_selected(&h, &form);
}

#[test]
fn extrusion_of_one_open_line_is_a_surface() {
    // Revit: one open curve extrudes to a surface.
    let mut d = Definition::default();
    let l = line(&mut d, [0., 0., 0.], [2000., 0., 0.]);
    let mut h = opened(d);
    select(&mut h, std::slice::from_ref(&l));
    let before = definition(&h);
    ribbon(&mut h, "Extrusion");
    let (form, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no surface: {e}"));
    assert!(!mesh.closed, "a surface");
    assert!(!mesh.vertices.is_empty());
    assert_made_and_selected(&h, &form);
}

#[test]
fn extrusion_of_two_loops_selected_is_one_solid_each_both_selected_after() {
    // The docs: Extrusion extrudes each run.
    let (d, loops) = three_loops();
    let mut h = opened(d);
    let both: Vec<String> = loops[0].iter().chain(&loops[2]).cloned().collect();
    select(&mut h, &both);
    let before = definition(&h);
    ribbon(&mut h, "Extrusion");
    let d = definition(&h);
    assert_eq!(d.nodes.len(), before.nodes.len() + 2, "two extrusions: {}", said(&h));
    let made: Vec<String> = d.nodes[before.nodes.len()..].iter().map(|n| n.id.clone()).collect();
    for id in &made {
        assert!(form_mesh(&h, id).unwrap_or_else(|e| panic!("{e}")).closed);
    }
    assert_eq!(selected(&h), made, "both selected");
}

#[test]
fn a_box_round_a_loop_and_its_points_then_extrusion_makes_the_solid_of_its_curves() {
    // Revit: a window takes points and curves; Create Form takes the curves.
    let (d, l) = one_loop();
    let mut h = opened(d);
    let (lo, hi) = screen_box(&h, &BASE, 40.);
    drag(&mut h, lo, hi);
    let taken = selected(&h);
    assert_eq!(taken.len(), 8, "the four points and the four lines: {taken:?}");
    let before = definition(&h);
    ribbon(&mut h, "Extrusion");
    let (form, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no extrusion: {e}"));
    let Operation::Extrude { chain, .. } = &form.operation else { panic!("{:?}", form.operation) };
    let mut ids = chain.ids().to_vec();
    ids.sort();
    let mut lines = l.clone();
    lines.sort();
    assert_eq!(ids, lines, "the loop's four lines, not its points");
    assert!(mesh.closed);
    assert_made_and_selected(&h, &form);
}

// ---------- Loft ----------

#[test]
fn loft_of_three_loops_clicked_and_ctrl_clicked_is_one_closed_solid_through_them_in_the_order_picked() {
    let (d, loops) = three_loops();
    let mut h = opened(d);
    select(&mut h, &loops.concat());
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    let (loft, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    assert_eq!(profiles(&loft), loops.to_vec(), "a profile a loop, in the order picked");
    assert!(mesh.closed, "a closed solid");
    assert!((height(&mesh) - 3000.).abs() < 0.01, "from the base to the top: {}", height(&mesh));
    assert!(has_vertex(&mesh, MIDDLE[0]), "through the middle loop's corner");
    assert_made_and_selected(&h, &loft);
}

#[test]
fn loft_of_the_loops_picked_top_first_runs_through_them_top_first() {
    let (d, loops) = three_loops();
    let mut h = opened(d);
    let order = [loops[2].clone(), loops[1].clone(), loops[0].clone()];
    select(&mut h, &order.concat());
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    let (loft, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    assert_eq!(profiles(&loft), order.to_vec());
    assert!(mesh.closed);
}

#[test]
fn loft_of_two_loops_whose_curves_are_picked_in_turn_makes_one_profile_of_each_loop() {
    // The curves of the base and the top picked alternately, a curve of one then a curve of the other: two runs, in the order of
    // each run's first curve picked.
    let (d, loops) = three_loops();
    let mut h = opened(d);
    let mixed: Vec<String> = (0..4).flat_map(|k| [loops[0][k].clone(), loops[2][k].clone()]).collect();
    select(&mut h, &mixed);
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    let (loft, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    assert_eq!(profiles(&loft), vec![loops[0].clone(), loops[2].clone()]);
    assert!(mesh.closed);
}

#[test]
fn loft_picked_up_first_takes_the_loops_clicked_after_and_finish_makes_the_solid() {
    let (d, loops) = three_loops();
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    assert_eq!(tool_in_hand(&h), Draw::Form { form: Form::Loft, void: false, first: None });
    assert!(h.query_all_by_label("Finish").next().is_some(), "Finish is in front: {}", said(&h));
    click_curves(&mut h, &loops[0], Modifiers::NONE);
    click_curves(&mut h, &loops[1], Modifiers::CTRL);
    click_curves(&mut h, &loops[2], Modifiers::NONE);
    assert_eq!(selected(&h), loops.concat(), "a click picks, a Ctrl click too");
    ribbon(&mut h, "Finish");
    let (loft, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    assert_eq!(profiles(&loft), loops.to_vec());
    assert!(mesh.closed);
    assert_made_and_selected(&h, &loft);
}

#[test]
fn loft_of_two_open_lines_is_a_surface() {
    // Revit: two open curves loft to a surface.
    let mut d = Definition::default();
    let a = line(&mut d, [0., 0., 0.], [2000., 0., 0.]);
    let b = line(&mut d, [0., 1500., 800.], [2000., 1500., 800.]);
    let mut h = opened(d);
    select(&mut h, &[a.clone(), b.clone()]);
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    let (loft, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no surface: {e}"));
    assert_eq!(profiles(&loft), vec![vec![a], vec![b]]);
    assert!(!mesh.closed, "a surface");
    assert_made_and_selected(&h, &loft);
}

#[test]
fn loft_of_a_square_and_a_triangle_is_a_closed_solid() {
    // Revit lofts closed loops of different numbers of sides.
    let mut d = Definition::default();
    let square = lines_round(&mut d, &BASE);
    let triangle = lines_round(&mut d, &TRIANGLE);
    let mut h = opened(d);
    select(&mut h, &[square.clone(), triangle.clone()].concat());
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    let (loft, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    assert_eq!(profiles(&loft), vec![square, triangle]);
    assert!(mesh.closed, "a closed solid");
    assert!(has_vertex(&mesh, TRIANGLE[2]) && has_vertex(&mesh, BASE[2]), "through both loops' corners");
}

#[test]
fn loft_of_two_warped_loops_of_four_lines_is_a_closed_solid_through_their_corners() {
    // Revit lofts closed loops that aren't flat: each square with a corner raised 400.
    let raise = |q: [P3; 4]| {
        let mut q = q;
        q[2][2] += 400.;
        q
    };
    let mut d = Definition::default();
    let low = lines_round(&mut d, &raise(BASE));
    let high = lines_round(&mut d, &raise(TOP));
    let mut h = opened(d);
    select(&mut h, &[low.clone(), high.clone()].concat());
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    let (_, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    assert!(mesh.closed, "a closed solid");
    assert!(has_vertex(&mesh, raise(BASE)[2]) && has_vertex(&mesh, raise(TOP)[2]), "through the raised corners");
}

#[test]
fn loft_of_one_loop_alone_is_refused_saying_why_in_the_window() {
    let (d, l) = one_loop();
    let mut h = opened(d);
    select(&mut h, &l);
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    assert_refused_with_reason_shown(&h, &before);
    assert_eq!(selected(&h), l, "the selection as it was");
    assert_eq!(tool_in_hand(&h), Draw::Modify, "made at once: the tool put down");
}

#[test]
fn loft_of_a_loop_and_an_open_line_is_refused_saying_why_in_the_window() {
    let mut d = Definition::default();
    let square = lines_round(&mut d, &BASE);
    let open = line(&mut d, [0., 0., 1500.], [2000., 0., 1500.]);
    let mut h = opened(d);
    let all: Vec<String> = square.iter().cloned().chain(std::iter::once(open)).collect();
    select(&mut h, &all);
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    assert_refused_with_reason_shown(&h, &before);
    assert_eq!(selected(&h), all, "the selection as it was");
}

#[test]
fn a_loft_refused_by_enter_keeps_the_tool_in_hand_with_the_curves_picked() {
    // The docs: picked, the tool still in hand to pick again.
    let (d, l) = one_loop();
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    click_curves(&mut h, &l, Modifiers::NONE);
    key(&mut h, Key::Enter);
    assert_refused_with_reason_shown(&h, &before);
    assert_eq!(selected(&h), l, "the curves still picked");
    assert_eq!(tool_in_hand(&h), Draw::Form { form: Form::Loft, void: false, first: None });
}

#[test]
fn a_form_made_after_one_was_refused_clears_the_reason_from_the_window() {
    let (d, loops) = three_loops();
    let mut h = opened(d);
    select(&mut h, &loops[0]);
    ribbon(&mut h, "Loft");
    assert!(h.state().status.error, "one loop alone is refused");
    let text = h.state().status.text.clone();
    select(&mut h, &[loops[0].clone(), loops[2].clone()].concat());
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    assert!(!h.state().status.error, "{}", said(&h));
    assert!(h.query_by_label_contains(&text).is_none(), "the reason is gone: {text}");
}

#[test]
fn a_box_round_two_loops_then_loft_makes_the_solid_through_them() {
    let mut d = Definition::default();
    let low = lines_round(&mut d, &BASE);
    let high = lines_round(&mut d, &TOP);
    let mut h = opened(d);
    let corners: Vec<P3> = BASE.iter().chain(&TOP).copied().collect();
    let (lo, hi) = screen_box(&h, &corners, 40.);
    drag(&mut h, lo, hi);
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    let (loft, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    assert_eq!(profiles(&loft), vec![low, high]);
    assert!(mesh.closed);
}

#[test]
fn a_box_drawn_while_the_loft_tool_picks_adds_the_curves_inside_to_those_picked() {
    // Revit: where a tool asks for elements and then Finish (Move or Copy with nothing selected, say), a window picks them.
    let mut d = Definition::default();
    let low = lines_round(&mut d, &BASE);
    let high = lines_round(&mut d, &TOP);
    let mut h = opened(d);
    ribbon(&mut h, "Loft");
    let (lo, hi) = screen_box(&h, &BASE, 40.);
    drag(&mut h, lo, hi);
    let mut picked = selected(&h);
    picked.sort();
    let mut expected = low.clone();
    expected.sort();
    assert_eq!(picked, expected, "the base's lines, its points left out: {}", said(&h));
    assert_eq!(tool_in_hand(&h), Draw::Form { form: Form::Loft, void: false, first: None });
    click_curves(&mut h, &high, Modifiers::NONE);
    let before = definition(&h);
    key(&mut h, Key::Enter);
    let (loft, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    assert_eq!(profiles(&loft).len(), 2);
    assert!(mesh.closed);
}

// ---------- Enter, Finish and Escape ----------

#[test]
fn enter_and_finish_with_nothing_picked_make_nothing_and_keep_the_tool() {
    let (d, _) = three_loops();
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    key(&mut h, Key::Enter);
    ribbon(&mut h, "Finish");
    assert_eq!(definition(&h), before);
    assert_eq!(tool_in_hand(&h), Draw::Form { form: Form::Loft, void: false, first: None });
    assert!(!h.state().status.error, "{}", said(&h));
}

#[test]
fn escape_in_the_loft_tool_puts_it_down_and_leaves_the_curves_picked_selected() {
    let (d, loops) = three_loops();
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    click_curves(&mut h, &loops[0], Modifiers::NONE);
    key(&mut h, Key::Escape);
    assert_eq!(tool_in_hand(&h), Draw::Modify);
    assert_eq!(selected(&h), loops[0]);
    assert_eq!(definition(&h), before, "nothing made");
}

#[test]
fn a_click_on_a_form_or_on_empty_space_in_the_loft_tool_picks_nothing() {
    let (mut d, loops) = three_loops();
    let ext = d.add_extrusion(&loops[0], 300., false).unwrap();
    let mut h = opened(d);
    ribbon(&mut h, "Loft");
    // The middle of the extrusion's top, far from its edges.
    let top = screen(&h, [1000., 750., 300.]);
    click_screen(&mut h, top, Modifiers::NONE);
    assert!(selected(&h).is_empty(), "a form isn't picked: {:?} (form {ext:?})", selected(&h));
    let empty = h.state().active_family().unwrap().modeller.rect.left_center() + vec2(24., 0.);
    click_screen(&mut h, empty, Modifiers::NONE);
    assert!(selected(&h).is_empty());
    assert_eq!(tool_in_hand(&h), Draw::Form { form: Form::Loft, void: false, first: None }, "still picking");
}

// ---------- Patch ----------

#[test]
fn patch_of_a_loop_selected_is_a_surface_made_at_once() {
    let (d, l) = one_loop();
    let mut h = opened(d);
    select(&mut h, &l);
    let before = definition(&h);
    ribbon(&mut h, "Patch");
    let (patch, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no patch: {e}"));
    assert!(matches!(&patch.operation, Operation::Patch { chain } if chain.ids() == l.as_slice()), "{:?}", patch.operation);
    assert!(!mesh.closed, "a surface");
    assert_made_and_selected(&h, &patch);
}

#[test]
fn patch_of_a_warped_loop_picked_with_ctrl_clicks_spans_its_raised_corner() {
    let mut corners = BASE;
    corners[2][2] = 400.;
    let mut d = Definition::default();
    let l = lines_round(&mut d, &corners);
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Patch");
    // In a tool of the Forms panel Ctrl and a click picks as a click does.
    click_curves(&mut h, &l, Modifiers::CTRL);
    assert_eq!(selected(&h), l);
    ribbon(&mut h, "Finish");
    let (_, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no patch: {e}"));
    assert!(!mesh.closed);
    assert!(has_vertex(&mesh, corners[2]), "through the raised corner");
    assert!(mesh.vertices.iter().any(|v| v[2] > 10. && v[2] < 390.), "a curved surface between the corners");
}

// ---------- Sweep ----------

#[test]
fn sweep_of_a_section_and_its_rail_selected_rail_last_is_made_at_once() {
    let (d, rail, section) = rail_and_section();
    let mut h = opened(d);
    let all: Vec<String> = section.iter().cloned().chain(std::iter::once(rail.clone())).collect();
    select(&mut h, &all);
    let before = definition(&h);
    ribbon(&mut h, "Sweep");
    let (sweep, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no sweep: {e}"));
    assert!(
        matches!(&sweep.operation, Operation::Sweep { path, section: Some(s), .. } if path.ids() == [rail.clone()] && s.ids() == section.as_slice()),
        "{:?}",
        sweep.operation
    );
    assert!(mesh.closed, "a closed solid");
    assert_made_and_selected(&h, &sweep);
}

#[test]
fn sweep_along_a_rail_of_two_lines_picked_as_one_run_is_made_at_once() {
    let mut d = Definition::default();
    let (a, b, c) = (d.add_point([0., 0., 500.]), d.add_point([2000., 0., 500.]), d.add_point([2000., 1500., 500.]));
    let first = d.add_chain(&[a, b.clone()], false).unwrap();
    let second = d.add_chain(&[b, c], false).unwrap();
    let section = lines_round(&mut d, &SECTION);
    let mut h = opened(d);
    // The rail's second line first.
    let all: Vec<String> = [second.clone(), first.clone()].into_iter().chain(section.iter().cloned()).collect();
    select(&mut h, &all);
    let before = definition(&h);
    ribbon(&mut h, "Sweep");
    let (sweep, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no sweep: {e}"));
    let Operation::Sweep { path, .. } = &sweep.operation else { panic!("{:?}", sweep.operation) };
    let mut ids = path.ids().to_vec();
    ids.sort();
    let mut rail = vec![first, second];
    rail.sort();
    assert_eq!(ids, rail, "both lines, one rail");
    assert!(mesh.closed);
    assert!(mesh.vertices.iter().any(|v| v[1] > 1400.), "round the corner and along the second line");
}

#[test]
fn sweep_picked_in_two_steps_with_finish_makes_the_sweep() {
    let (d, rail, section) = rail_and_section();
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Sweep");
    assert_eq!(asks(&h), "Pick the rail's curves, then press Enter or Finish; Escape cancels.");
    click_curve(&mut h, &rail, Modifiers::NONE);
    ribbon(&mut h, "Finish");
    assert_eq!(holds(&h), Some(vec![rail.clone()]));
    assert_eq!(asks(&h), "Pick the section's curves, then press Enter or Finish; Escape goes back to the rail.");
    click_curves(&mut h, &section, Modifiers::NONE);
    ribbon(&mut h, "Finish");
    let (sweep, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no sweep: {e}"));
    assert!(mesh.closed);
    assert_made_and_selected(&h, &sweep);
}

#[test]
fn sweep_of_an_open_section_picked_after_its_rail_is_a_surface() {
    // The docs: an open section sweeps to a surface, picked in two steps.
    let mut d = Definition::default();
    let rail = line(&mut d, [0., 0., 500.], [2000., 0., 500.]);
    let open = line(&mut d, [0., -300., 200.], [0., 300., 800.]);
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Sweep");
    click_curve(&mut h, &rail, Modifiers::NONE);
    key(&mut h, Key::Enter);
    click_curve(&mut h, &open, Modifiers::NONE);
    key(&mut h, Key::Enter);
    let (sweep, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no sweep: {e}"));
    assert!(matches!(&sweep.operation, Operation::Sweep { section: Some(s), .. } if s.ids() == [open.clone()]), "{:?}", sweep.operation);
    assert!(!mesh.closed, "a surface");
}

// ---------- Swept Blend ----------

/// A rail, `SECTION` round its start and `END_SECTION` round its end: the rail's id and the sections'.
fn rail_and_two_sections() -> (Definition, String, Vec<String>, Vec<String>) {
    let (mut d, rail, first) = rail_and_section();
    let second = lines_round(&mut d, &END_SECTION);
    (d, rail, first, second)
}

#[test]
fn swept_blend_picked_up_first_takes_the_rail_then_the_sections_by_ctrl_click_and_finish() {
    let (d, rail, first, second) = rail_and_two_sections();
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Swept Blend");
    click_curve(&mut h, &rail, Modifiers::CTRL);
    ribbon(&mut h, "Finish");
    assert_eq!(holds(&h), Some(vec![rail.clone()]));
    click_curves(&mut h, &first, Modifiers::CTRL);
    click_curves(&mut h, &second, Modifiers::CTRL);
    ribbon(&mut h, "Finish");
    let (blend, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no swept blend: {e}"));
    assert!(
        matches!(&blend.operation, Operation::SweptBlend { path, sections } if path.ids() == [rail.clone()]
            && sections.iter().map(|s| s.ids().to_vec()).collect::<Vec<_>>() == vec![first.clone(), second.clone()]),
        "{:?}",
        blend.operation
    );
    assert!(mesh.closed);
    assert_made_and_selected(&h, &blend);
}

#[test]
fn swept_blend_of_one_section_is_refused_saying_why_and_keeps_the_rail_and_the_section() {
    let (d, rail, first, _) = rail_and_two_sections();
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Swept Blend");
    click_curve(&mut h, &rail, Modifiers::NONE);
    key(&mut h, Key::Enter);
    click_curves(&mut h, &first, Modifiers::NONE);
    key(&mut h, Key::Enter);
    assert_refused_with_reason_shown(&h, &before);
    assert_eq!(holds(&h), Some(vec![rail]), "the rail still held");
    assert_eq!(selected(&h), first, "the section still picked");
}

// ---------- Revolve ----------

#[test]
fn revolve_of_its_axis_and_a_profile_selected_axis_first_is_made_at_once_about_the_axis() {
    let (d, profile, axis) = profile_and_axis();
    let mut h = opened(d);
    let all: Vec<String> = std::iter::once(axis.clone()).chain(profile.iter().cloned()).collect();
    select(&mut h, &all);
    let before = definition(&h);
    ribbon(&mut h, "Revolve");
    let (revolve, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no revolve: {e}"));
    assert!(
        matches!(&revolve.operation, Operation::Revolve { profile: p, axis: a, .. } if p.ids() == profile.as_slice() && *a == axis),
        "{:?}",
        revolve.operation
    );
    assert!(mesh.closed, "a ring");
    assert!(mesh.vertices.iter().any(|v| v[0] < -990.), "all the way round the axis");
    assert_made_and_selected(&h, &revolve);
}

#[test]
fn revolve_about_a_line_out_of_the_profiles_plane_is_refused_saying_why_and_still_waits_for_the_axis() {
    let (mut d, profile, _) = profile_and_axis();
    let off = line(&mut d, [0., 600., 0.], [0., 600., 1500.]);
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Revolve");
    click_curves(&mut h, &profile, Modifiers::NONE);
    key(&mut h, Key::Enter);
    assert_eq!(holds(&h), Some(profile.clone()));
    click_curve(&mut h, &off, Modifiers::NONE);
    assert_refused_with_reason_shown(&h, &before);
    assert_eq!(holds(&h), Some(profile), "the profile still held");
    assert_eq!(asks(&h), "Click the axis, a straight line in the profile's plane; Escape goes back to the profile.");
}

#[test]
fn escape_after_revolves_profile_is_taken_goes_back_to_it_picked() {
    let (d, profile, _) = profile_and_axis();
    let mut h = opened(d);
    ribbon(&mut h, "Revolve");
    click_curves(&mut h, &profile, Modifiers::NONE);
    key(&mut h, Key::Enter);
    key(&mut h, Key::Escape);
    assert_eq!(holds(&h), None);
    assert_eq!(selected(&h), profile);
    assert_eq!(asks(&h), "Pick the profile's curves, then press Enter or Finish; Escape cancels.");
}

// ---------- Undo and Redo ----------

#[test]
fn undo_after_a_loft_takes_it_back_and_redo_brings_it_back() {
    let (d, loops) = three_loops();
    let mut h = opened(d);
    select(&mut h, &loops.concat());
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    let after = definition(&h);
    assert_eq!(after.nodes.len(), before.nodes.len() + 1, "{}", said(&h));
    ribbon(&mut h, "Undo");
    assert_eq!(definition(&h), before, "the loft taken back, the loops kept");
    ribbon(&mut h, "Redo");
    assert_eq!(definition(&h), after, "the loft back");
    let loft = after.nodes.last().unwrap();
    assert!(form_mesh(&h, &loft.id).unwrap_or_else(|e| panic!("{e}")).closed);
}

#[test]
fn ctrl_z_after_an_extrusion_made_with_the_tool_takes_it_back_and_ctrl_y_brings_it_back() {
    let (d, l) = one_loop();
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Extrusion");
    click_curves(&mut h, &l, Modifiers::NONE);
    key(&mut h, Key::Enter);
    let after = definition(&h);
    assert_eq!(after.nodes.len(), before.nodes.len() + 1, "{}", said(&h));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(definition(&h), before, "the extrusion taken back");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    h.run();
    assert_eq!(definition(&h), after, "the extrusion back");
}

// ---------- a form's points dragged after ----------

#[test]
fn a_loft_follows_a_corner_of_its_top_loop_dragged_and_stays_a_closed_solid() {
    let (d, loops) = three_loops();
    let corner = point_at(&d, TOP[2]);
    let mut h = opened(d);
    select(&mut h, &loops.concat());
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    let (loft, _) = made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    let to = [2400., 1800., 3000.];
    drag_point(&mut h, &corner, to);
    let at = evaluation(&h).origin(&corner).unwrap();
    assert!((at[0] - TOP[2][0]).abs() > 100. && (at[2] - 3000.).abs() < 1e-6, "the corner moved along the level: {at:?}");
    let mesh = form_mesh(&h, &loft.id).unwrap_or_else(|e| panic!("the loft fails after the drag: {e}"));
    assert!(mesh.closed, "still a closed solid");
    assert!(has_vertex(&mesh, at), "through the corner where it is now");
    assert!(evaluation(&h).diagnostics.iter().all(|x| x.warning), "{:?}", evaluation(&h).diagnostics);
}

#[test]
fn an_extrusion_follows_a_corner_dragged_and_undo_puts_both_back() {
    let (d, l) = one_loop();
    let corner = point_at(&d, BASE[2]);
    let mut h = opened(d);
    select(&mut h, &l);
    let before = definition(&h);
    ribbon(&mut h, "Extrusion");
    let (ext, _) = made(&h, &before).unwrap_or_else(|e| panic!("no extrusion: {e}"));
    let made_def = definition(&h);
    drag_point(&mut h, &corner, [2500., 1900., 0.]);
    let at = evaluation(&h).origin(&corner).unwrap();
    let mesh = form_mesh(&h, &ext.id).unwrap_or_else(|e| panic!("the extrusion fails after the drag: {e}"));
    assert!(mesh.closed && has_vertex(&mesh, at), "a closed solid through the corner where it is now: {at:?}");
    ribbon(&mut h, "Undo");
    assert_eq!(definition(&h), made_def, "the drag is one step of the history");
    assert!(has_vertex(&form_mesh(&h, &ext.id).unwrap(), BASE[2]));
}

#[test]
fn a_sweep_follows_the_end_of_its_rail_dragged() {
    let (d, rail, section) = rail_and_section();
    let end = point_at(&d, [2000., 0., 500.]);
    let mut h = opened(d);
    let all: Vec<String> = std::iter::once(rail).chain(section).collect();
    select(&mut h, &all);
    let before = definition(&h);
    ribbon(&mut h, "Sweep");
    let (sweep, _) = made(&h, &before).unwrap_or_else(|e| panic!("no sweep: {e}"));
    tool_down(&mut h);
    drag_point(&mut h, &end, [3000., 0., 500.]);
    let at = evaluation(&h).origin(&end).unwrap();
    assert!(at[0] > 2500., "the rail's end moved: {at:?}");
    let mesh = form_mesh(&h, &sweep.id).unwrap_or_else(|e| panic!("the sweep fails after the drag: {e}"));
    assert!(mesh.closed);
    let reach = mesh.vertices.iter().map(|v| v[0]).fold(f64::MIN, f64::max);
    assert!((reach - at[0]).abs() < 1., "to the rail's end where it is now: {reach} and {}", at[0]);
}

#[test]
fn a_corner_dragged_across_its_extrusion_so_the_loop_crosses_itself_says_why_in_the_window() {
    // Revit tells the user a form can't be made of what an edit leaves, rather than leaving it silently gone.
    let (d, l) = one_loop();
    let corner = point_at(&d, BASE[2]);
    let mut h = opened(d);
    select(&mut h, &l);
    let before = definition(&h);
    ribbon(&mut h, "Extrusion");
    let (ext, _) = made(&h, &before).unwrap_or_else(|e| panic!("no extrusion: {e}"));
    // To (2000, -800): its side back to (0, 1500) crosses the side from (0, 0) to (2000, 0).
    drag_point(&mut h, &corner, [2000., -800., 0.]);
    let r = evaluation(&h);
    let problem = r.diagnostics.iter().find(|x| !x.warning && x.node == ext.id);
    let Some(problem) = problem else { panic!("the extrusion is still made: {:?}", r.values.get(&ext.id).map(|_| ())) };
    assert!(
        h.query_by_label_contains(&problem.message).is_some() || h.state().status.text.contains(&problem.message),
        "the reason is shown in the window: {}",
        problem.message
    );
}

/// Modify in hand, nothing selected: Escape over the view.
fn tool_down(h: &mut Harness<BimApp>) {
    if tool_in_hand(h) != Draw::Modify {
        key(h, Key::Escape);
    }
    assert_eq!(tool_in_hand(h), Draw::Modify);
}

// ---------- a family that isn't adaptive: its forms are sketched ----------

/// A box from Ref. Level up to 600, in a family that isn't adaptive, open in the Rev profile on its plan.
const BOX_FAMILY: &str = r#"family {"name": "Box", "category": "generic", "parameters": [{"name": "Height", "value": 600}], "types": {"T": {}}, "forms": [{"profile": [[0, 0], [400, 0], [400, 300], [0, 300]], "from": 0, "to": "Height"}]}"#;

fn sketching_family() -> Harness<'static, BimApp> {
    let mut h = app(BOX_FAMILY);
    h.set_size(vec2(1600., 1200.));
    h.run();
    h.state_mut().edit_family("Box");
    h.run();
    let at = h.get_all_by_label("Ref. Level").next().map(|n| n.rect().center()).expect("the browser's Ref. Level");
    click_at(&mut h, at);
    h.run();
    h
}

fn editor<'a>(h: &'a Harness<'_, BimApp>) -> &'a crate::editor::FamilyEditor {
    h.state().active_family().expect("a family open")
}

fn button(h: &mut Harness<BimApp>, label: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::Button, label).click();
    h.run();
}

/// A click at point `q` of the plane being sketched on, in its own axes.
fn click_plane(h: &mut Harness<BimApp>, q: P2) {
    let ed = editor(h);
    let frame = ed.plane_set().frame(&ed.sketch.as_ref().expect("sketching").host).unwrap();
    let at = ed.views.screen_of(frame.point(q, 0.0)).expect("a view shown");
    click_at(h, at);
}

#[test]
fn a_family_that_isnt_adaptive_offers_its_sketched_forms_and_no_loft_or_patch() {
    let mut h = sketching_family();
    ribbon(&mut h, "Create");
    for label in ["Extrusion", "Blend", "Revolve", "Sweep", "Swept Blend", "Void Forms"] {
        assert!(h.query_all_by_label(label).next().is_some(), "{label} is offered");
    }
    for label in ["Loft", "Patch"] {
        assert!(h.query_all_by_label(label).next().is_none(), "{label} is an adaptive family's");
    }
}

#[test]
fn a_sketched_extrusion_undone_comes_back_with_redo() {
    let mut h = sketching_family();
    button(&mut h, "Extrusion");
    button(&mut h, "Rectangle");
    click_plane(&mut h, P2(-1000., -800.));
    click_plane(&mut h, P2(-600., -500.));
    button(&mut h, "Finish Edit Mode");
    assert!(!editor(&h).sketching());
    let after = editor(&h).draft_family().unwrap();
    assert_eq!(after.forms.len(), 2, "{}", said(&h));
    ribbon(&mut h, "Undo");
    assert_eq!(editor(&h).draft_family().unwrap().forms.len(), 1);
    ribbon(&mut h, "Redo");
    assert_eq!(editor(&h).draft_family().unwrap(), after, "the extrusion back");
}

#[test]
fn finish_on_an_open_sketch_shows_why_in_the_window_and_keeps_sketching() {
    let mut h = sketching_family();
    let before = editor(&h).draft_family().unwrap();
    button(&mut h, "Extrusion");
    button(&mut h, "Line");
    for q in [P2(-1000., -800.), P2(-600., -800.), P2(-600., -500.)] {
        click_plane(&mut h, q);
    }
    key(&mut h, Key::Escape);
    button(&mut h, "Finish Edit Mode");
    assert!(editor(&h).sketching(), "still sketching");
    let text = h.state().status.text.clone();
    assert!(h.state().status.error && !text.is_empty(), "{}", said(&h));
    assert!(h.query_by_label_contains(&text).is_some(), "the reason is shown in the window: {text}");
    assert_eq!(editor(&h).draft_family().unwrap(), before);
}

#[test]
fn escape_while_sketching_an_extrusion_ends_the_line_but_stays_in_the_sketch() {
    // Revit: Escape ends the chain of lines, and again puts the drawing tool down; sketch mode is left by Finish or Cancel.
    let mut h = sketching_family();
    button(&mut h, "Extrusion");
    button(&mut h, "Line");
    click_plane(&mut h, P2(-1000., -800.));
    click_plane(&mut h, P2(-600., -800.));
    key(&mut h, Key::Escape);
    key(&mut h, Key::Escape);
    assert!(editor(&h).sketching(), "still sketching");
    assert_eq!(editor(&h).sketch.as_ref().unwrap().sketch.lines.len(), 1, "the line drawn kept");
}

// ---------- as he builds them: placement points, points over them, loops of two-point splines ----------

/// How high over its placement point the lower and the upper point of each pair stand.
const LOWER: f64 = 100.;
const UPPER: f64 = 250.;

/// The placement points of [`panel_of_two_point_splines`], 1 to 4: a quadrilateral a little off the level and off square.
const PLACED: [P3; 4] = [[0., 0., 0.], [900., 0., -12.], [850., 750., 8.], [0., 700., -20.]];

fn named(id: &str, operation: Operation) -> Node {
    Node { id: id.into(), name: id.into(), operation, appearance: Appearance::default() }
}

/// A panel built as his other family is: four placement points `p1` to `p4`; over each, on its XY plane, a lower point `lo`
/// `LOWER` up and an upper one `hi` `UPPER` up; a loop of four splines of two points each through the lower points and one
/// through the upper, drawn not all one way round. The definition, the lower loop and the upper, each in the order it runs.
fn panel_of_two_point_splines(placed: [P3; 4]) -> (Definition, Vec<String>, Vec<String>) {
    let mut nodes = Vec::new();
    for (k, at) in placed.into_iter().enumerate() {
        let n = k as u32 + 1;
        let host = Host::Adaptive { number: n, frame: Frame::at(at), orients: OrientsTo::Host };
        nodes.push(named(&format!("p{n}"), Operation::Point { host, transform: Transform::default() }));
        for (id, up) in [(format!("lo{n}"), LOWER), (format!("hi{n}"), UPPER)] {
            let transform = Transform { offset: [Expr::Number(0.), Expr::Number(0.), Expr::Number(up)], rotation: Default::default() };
            nodes.push(named(&id, Operation::Point { host: Host::Plane { point: format!("p{n}"), plane: Plane::Xy }, transform }));
        }
    }
    let mut loops = Vec::new();
    for at in ["lo", "hi"] {
        // Round the loop 1, 2, 3, 4, the third and the fourth spline drawn backwards.
        let ends = [(1, 2), (2, 3), (4, 3), (1, 4)];
        let ids: Vec<String> = (1..=4).map(|k| format!("{at}-side{k}")).collect();
        for (id, (a, b)) in ids.iter().zip(ends) {
            nodes.push(named(id, Operation::Spline { points: vec![format!("{at}{a}"), format!("{at}{b}")], closed: false }));
        }
        loops.push(ids);
    }
    let upper = loops.pop().unwrap_or_default();
    let lower = loops.pop().unwrap_or_default();
    let d = Definition { nodes, ..Definition::default() };
    let r = d.evaluate(&Default::default(), &d.preview);
    assert!(r.diagnostics.iter().all(|x| x.warning), "the family evaluates: {:?}", r.diagnostics);
    (d, lower, upper)
}

/// Reference points at `corners` and a spline of two points from each to the next, round: the splines' ids, in the order they run.
fn two_point_splines_round(d: &mut Definition, corners: &[P3]) -> Vec<String> {
    let points: Vec<String> = corners.iter().map(|c| d.add_point(*c)).collect();
    (0..points.len()).map(|k| d.add_spline(&[points[k].clone(), points[(k + 1) % points.len()].clone()], false).unwrap()).collect()
}

/// Where point `id` is, as the view evaluates the family.
fn origin(h: &Harness<BimApp>, id: &str) -> P3 {
    evaluation(h).origin(id).unwrap_or_else(|| panic!("no point `{id}`"))
}

#[test]
fn loft_of_two_loops_of_two_point_splines_one_over_the_other_is_a_closed_solid_between_them() {
    // His other family's loft: Revit lofts two closed loops into a solid, whatever curves they are made of.
    let (d, lower, upper) = panel_of_two_point_splines(PLACED);
    let mut h = opened(d);
    select(&mut h, &[lower.clone(), upper.clone()].concat());
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    let (loft, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    assert_eq!(profiles(&loft), vec![lower, upper], "a profile a loop");
    assert!(mesh.closed, "a closed solid");
    for id in ["lo1", "lo2", "lo3", "lo4", "hi1", "hi2", "hi3", "hi4"] {
        assert!(has_vertex(&mesh, origin(&h, id)), "through {id}");
    }
    assert_made_and_selected(&h, &loft);
}

/// The placement points of a panel that lies on the level: each of its loops is flat.
const LEVEL: [P3; 4] = [[0., 0., 0.], [900., 0., 0.], [850., 750., 0.], [0., 700., 0.]];

/// The loft between the two loops of a panel on the level, made in the window: the app and the loft's id.
fn level_panel_lofted() -> (Harness<'static, BimApp>, String) {
    let (d, lower, upper) = panel_of_two_point_splines(LEVEL);
    let mut h = opened(d);
    select(&mut h, &[lower, upper].concat());
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    let (loft, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    assert!(mesh.closed, "a closed solid");
    (h, loft.id)
}

#[test]
fn a_loft_of_two_level_loops_of_two_point_splines_follows_a_placement_point_dragged_along_the_level() {
    // As he works: the form made, then a placement point moved; the points over it, the loops and the loft follow.
    let (mut h, loft) = level_panel_lofted();
    drag_point(&mut h, "p3", [1150., 1000., 0.]);
    let at = origin(&h, "p3");
    assert!((at[0] - LEVEL[2][0]).abs() > 100. && at[2].abs() < 1e-6, "the placement point moved along the level: {at:?}");
    let mesh = form_mesh(&h, &loft).unwrap_or_else(|e| panic!("the loft fails after the drag: {e}"));
    assert!(mesh.closed, "still a closed solid");
    assert!(has_vertex(&mesh, origin(&h, "hi3")) && has_vertex(&mesh, origin(&h, "lo3")), "through the points over it where they are now");
    assert!(evaluation(&h).diagnostics.iter().all(|x| x.warning), "{:?}", evaluation(&h).diagnostics);
}

#[test]
fn a_loft_of_two_loops_of_two_point_splines_stays_a_closed_solid_when_a_placement_point_is_raised_by_its_arrow() {
    // A placement point raised off the level, by the arrow of its gizmo: neither loop is flat any more. Revit keeps the solid.
    let (mut h, loft) = level_panel_lofted();
    let from = origin(&h, "p3");
    let at = screen(&h, from);
    click_screen(&mut h, at, Modifiers::NONE);
    assert_eq!(selected(&h), vec!["p3".to_string()], "the placement point is selected");
    // The z arrow points up the screen from the point: a drag along it raises the point.
    let scale = h.state().active_family().unwrap().modeller.camera.unwrap().scale;
    let tip = screen(&h, [from[0], from[1], from[2] + 60. / scale]);
    let grab = at + (tip - at) * 0.7;
    drag(&mut h, grab, grab + vec2(0., -60.));
    let to = origin(&h, "p3");
    assert!(to[2] > from[2] + 20. && (to[0] - from[0]).abs() < 1e-6 && (to[1] - from[1]).abs() < 1e-6, "raised: {from:?} to {to:?}");
    let mesh = form_mesh(&h, &loft).unwrap_or_else(|e| panic!("the loft fails once the point is raised: {e}"));
    assert!(mesh.closed, "still a closed solid");
    assert!(has_vertex(&mesh, origin(&h, "hi3")) && has_vertex(&mesh, origin(&h, "lo3")), "through the points over it where they are now");
}

#[test]
fn patch_of_a_loop_of_four_two_point_splines_that_isnt_flat_spans_its_four_corners() {
    let (d, lower, _) = panel_of_two_point_splines(PLACED);
    let mut h = opened(d);
    select(&mut h, &lower);
    let before = definition(&h);
    ribbon(&mut h, "Patch");
    let (patch, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no patch: {e}"));
    assert!(!mesh.closed, "a surface");
    for id in ["lo1", "lo2", "lo3", "lo4"] {
        assert!(has_vertex(&mesh, origin(&h, id)), "through {id}");
    }
    assert_made_and_selected(&h, &patch);
}

#[test]
fn extrusion_of_a_level_loop_of_four_two_point_splines_is_a_closed_solid() {
    // Revit: one closed flat loop extrudes to a solid, its sides lines or splines.
    let mut d = Definition::default();
    let l = two_point_splines_round(&mut d, &BASE);
    let mut h = opened(d);
    select(&mut h, &l);
    let before = definition(&h);
    ribbon(&mut h, "Extrusion");
    let (form, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no extrusion: {e}"));
    assert!(mesh.closed, "a closed solid");
    assert!(BASE.iter().all(|c| has_vertex(&mesh, *c)), "through the loop's corners");
    assert_made_and_selected(&h, &form);
}

#[test]
fn extrusion_of_a_leaning_flat_loop_of_four_two_point_splines_is_a_closed_solid() {
    // The same loop on a plane that leans: z = 0.3 x + 0.3 y.
    let lean = |c: P3| [c[0], c[1], 0.3 * c[0] + 0.3 * c[1]];
    let corners: Vec<P3> = BASE.iter().map(|c| lean(*c)).collect();
    let mut d = Definition::default();
    let l = two_point_splines_round(&mut d, &corners);
    let mut h = opened(d);
    select(&mut h, &l);
    let before = definition(&h);
    ribbon(&mut h, "Extrusion");
    let (_, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no extrusion: {e}"));
    assert!(mesh.closed, "a closed solid");
    assert!(corners.iter().all(|c| has_vertex(&mesh, *c)), "through the loop's corners");
}

#[test]
fn sweep_of_a_square_section_along_a_closed_loop_of_two_point_splines_picked_in_two_steps_is_a_closed_ring() {
    // His other family's sweep: the rail a closed loop, the section a small square round it, square to it. The docs: with no
    // open run selected the tool picks in two steps.
    let mut d = Definition::default();
    let rail = two_point_splines_round(&mut d, &[[0., 0., 0.], [2000., 0., 0.], [2000., 1500., 0.], [0., 1500., 0.]]);
    // Round the middle of the rail's first side, 200 across and 200 up.
    let section =
        two_point_splines_round(&mut d, &[[1000., -100., -100.], [1000., 100., -100.], [1000., 100., 100.], [1000., -100., 100.]]);
    let mut h = opened(d);
    let before = definition(&h);
    ribbon(&mut h, "Sweep");
    click_curves(&mut h, &rail, Modifiers::NONE);
    ribbon(&mut h, "Finish");
    assert_eq!(holds(&h), Some(rail.clone()), "the loop taken as the rail: {}", said(&h));
    click_curves(&mut h, &section, Modifiers::NONE);
    ribbon(&mut h, "Finish");
    let (sweep, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no sweep: {e}"));
    assert!(
        matches!(&sweep.operation, Operation::Sweep { path, section: Some(s), .. } if path.ids() == rail.as_slice() && s.ids() == section.as_slice())
    );
    assert!(mesh.closed, "a closed ring");
    let reach = |i: usize| mesh.vertices.iter().fold((f64::MAX, f64::MIN), |(l, u), v| (l.min(v[i]), u.max(v[i])));
    let ((x0, x1), (y0, y1), (z0, z1)) = (reach(0), reach(1), reach(2));
    assert!((x0 + 100.).abs() < 1. && (x1 - 2100.).abs() < 1., "all the way round, 100 out each side: x {x0} to {x1}");
    assert!((y0 + 100.).abs() < 1. && (y1 - 1600.).abs() < 1., "all the way round, 100 out each side: y {y0} to {y1}");
    assert!((z0 + 100.).abs() < 1. && (z1 - 100.).abs() < 1., "200 high: z {z0} to {z1}");
    assert_made_and_selected(&h, &sweep);
}

#[test]
fn loft_of_three_open_splines_selected_is_a_surface_through_the_middle_one() {
    // The nine-point panel's own form, made in the window: a spline through each row of a 3 by 3 grid, the middle row 600 up.
    let mut d = Definition::default();
    let mut rows = Vec::new();
    for (y, z) in [(0., 0.), (1200., 600.), (2400., 0.)] {
        let points: Vec<String> = [0., 1200., 2400.].into_iter().map(|x| d.add_point([x, y, z])).collect();
        rows.push(d.add_spline(&points, false).unwrap());
    }
    let mut h = opened(d);
    select(&mut h, &rows);
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    let (loft, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no loft: {e}"));
    assert_eq!(profiles(&loft), rows.iter().map(|id| vec![id.clone()]).collect::<Vec<_>>());
    assert!(!mesh.closed, "a surface");
    let top = mesh.vertices.iter().map(|v| v[2]).fold(f64::MIN, f64::max);
    assert!((top - 600.).abs() < 1., "through the middle row, 600 up: {top}");
    assert!(has_vertex(&mesh, [0., 0., 0.]) && has_vertex(&mesh, [2400., 2400., 0.]), "from the first row to the last");
    assert_made_and_selected(&h, &loft);
}

// ---------- more of the tools ----------

#[test]
fn a_curve_picked_in_the_loft_tool_and_clicked_again_is_let_go() {
    // The docs: a click on a curve picks it (again, lets it go).
    let (d, l) = one_loop();
    let mut h = opened(d);
    ribbon(&mut h, "Loft");
    click_curves(&mut h, &l[..2], Modifiers::NONE);
    click_curve(&mut h, &l[0], Modifiers::NONE);
    assert_eq!(selected(&h), vec![l[1].clone()]);
    assert_eq!(tool_in_hand(&h), Draw::Form { form: Form::Loft, void: false, first: None });
}

#[test]
fn a_form_refused_is_no_step_of_the_history_undo_after_it_takes_back_the_form_made_before() {
    let (d, loops) = three_loops();
    let mut h = opened(d);
    select(&mut h, &loops[0]);
    let before = definition(&h);
    ribbon(&mut h, "Extrusion");
    made(&h, &before).unwrap_or_else(|e| panic!("no extrusion: {e}"));
    let with_extrusion = definition(&h);
    select(&mut h, &loops[2]);
    ribbon(&mut h, "Loft");
    assert!(h.state().status.error, "one loop alone is refused: {}", said(&h));
    assert_eq!(definition(&h), with_extrusion, "nothing made");
    ribbon(&mut h, "Undo");
    assert_eq!(definition(&h), before, "the extrusion taken back: the loft refused left no step");
}

#[test]
fn void_loft_from_void_forms_of_two_loops_selected_is_a_closed_void() {
    let (d, loops) = three_loops();
    let mut h = opened(d);
    select(&mut h, &[loops[0].clone(), loops[2].clone()].concat());
    let before = definition(&h);
    ribbon(&mut h, "Void Forms");
    h.get_by_label("Void Loft").click();
    h.run();
    let (loft, mesh) = made(&h, &before).unwrap_or_else(|e| panic!("no void loft: {e}"));
    assert!(loft.appearance.void, "a void");
    assert_eq!(profiles(&loft), vec![loops[0].clone(), loops[2].clone()]);
    assert!(mesh.closed, "a closed solid's shape");
    assert_made_and_selected(&h, &loft);
}

#[test]
fn void_extrusion_of_an_open_line_is_refused_saying_why_in_the_window() {
    // The docs: an open run extrudes to a surface, which a void can't be.
    let mut d = Definition::default();
    let l = line(&mut d, [0., 0., 0.], [2000., 0., 0.]);
    let mut h = opened(d);
    select(&mut h, std::slice::from_ref(&l));
    let before = definition(&h);
    ribbon(&mut h, "Void Forms");
    h.get_by_label("Void Extrusion").click();
    h.run();
    assert_refused_with_reason_shown(&h, &before);
    assert_eq!(selected(&h), vec![l], "the selection as it was");
}
