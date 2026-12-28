//! Forms test campaign (adaptive_loft_repro): written by the campaign's agents.
//!
//! A loft through three thin closed strips, made in the window as a user made it on the nine-point panel. Over each placement
//! point stand two points hosted on its XY plane, raised by the family's parameters (the lower by `Lift`, the upper by `Top`,
//! which is `Lift + Depth`); along each row of the grid runs a loop of four curves: a spline through the row's three upper
//! points, a spline through its three lower points, and a two-point spline at each end joining them, drawn not all one way
//! round. Each loop is a strip as thin as `Depth`, standing on its row and curved as the row is: with the points dragged in the
//! view, which moves them along the level, every row bows in plan and stays level, so no strip is flat. The twelve curves are
//! clicked with Modify a loop at a time (front, middle, back; the first clicked, the rest with Ctrl) and the Forms panel's Loft
//! pressed, or picked with the Loft tool and taken with Finish or Enter. In Revit, Create Form with them selected makes a solid
//! through the three loops in the order picked, the loops being any closed loops, flat or not, of any number of curves.
//!
//! The same loft is tried with two of the strips, with the rows raised or nudged off the level, with lines for the strips' ends,
//! and on the grid as it stands, where each strip is flat; and through three flat strips on an arch, for how it passes the
//! middle one.

use super::*;
use crate::adaptive_view::{Draw, Form};
use bimcraft_core::adaptive::{
    Appearance, Definition, Evaluated, Evaluation, Frame, Host, Mesh, Node, Operation, OrientsTo, Picked, Plane, Transform, chain,
};
use bimcraft_core::family::Expr;
use bimcraft_core::view3d::Camera;

/// How high the lower point of each pair stands over its placement point, and how thick each strip is, mm: the family's
/// parameters `Lift` and `Depth`.
const LIFT: f64 = 20.;
const DEPTH: f64 = 30.;

/// The nine-point panel's placement points 1 to 9 where it has them: a 3 by 3 grid 1200 apart, front 1, 2, 3; middle 8, 9, 4;
/// back 7, 6, 5.
const GRID: [[f64; 3]; 9] = [
    [0., 0., 0.],
    [1200., 0., 0.],
    [2400., 0., 0.],
    [2400., 1200., 0.],
    [2400., 2400., 0.],
    [1200., 2400., 0.],
    [0., 2400., 0.],
    [0., 1200., 0.],
    [1200., 1200., 0.],
];

/// The grid with points dragged in the view, as he dragged them: a drag moves a point along the work plane, the level, so each
/// row stays level and bows in plan.
const DRAGGED: [[f64; 3]; 9] = [
    [0., 0., 0.],
    [1200., 250., 0.],
    [2400., 0., 0.],
    [2450., 1150., 0.],
    [2400., 2400., 0.],
    [1150., 2650., 0.],
    [0., 2400., 0.],
    [-100., 1250., 0.],
    [1250., 1450., 0.],
];

/// The dragged grid with each row's middle point raised 150 and the middle row 100 more: the rows bow in plan and rise, so no
/// strip lies along a level plane.
const RAISED: [[f64; 3]; 9] = [
    [0., 0., 0.],
    [1200., 250., 150.],
    [2400., 0., 0.],
    [2450., 1150., 100.],
    [2400., 2400., 0.],
    [1150., 2650., 150.],
    [0., 2400., 0.],
    [-100., 1250., 100.],
    [1250., 1450., 250.],
];

/// The dragged grid with its points nudged a centimetre or two up or down, as points end up when they are moved about in 3D:
/// each row's plane leans a little from the level.
const NUDGED: [[f64; 3]; 9] = [
    [0., 0., 0.],
    [1200., 250., 7.],
    [2400., 0., -12.],
    [2450., 1150., -22.],
    [2400., 2400., 6.],
    [1150., 2650., 0.],
    [0., 2400., -10.],
    [-100., 1250., 5.],
    [1250., 1450., -15.],
];

/// The grid with its middle row raised 400 and each row's middle point 100 higher than its ends: every row stays in its
/// vertical plane, so every strip is flat, and the three stand on an arch from front to back.
const ARCHED: [[f64; 3]; 9] = [
    [0., 0., 0.],
    [1200., 0., 100.],
    [2400., 0., 0.],
    [2400., 1200., 400.],
    [2400., 2400., 0.],
    [1200., 2400., 100.],
    [0., 2400., 0.],
    [0., 1200., 400.],
    [1200., 1200., 500.],
];

/// The grid's rows, front, middle and back, each by its placement points from its left end.
const ROWS: [[usize; 3]; 3] = [[1, 2, 3], [8, 9, 4], [7, 6, 5]];

/// How a strip's two short ends are drawn: as he drew them, each a spline through its two points; or each a line.
#[derive(Clone, Copy)]
enum Ends {
    Splines,
    Lines,
}

/// A node named as its id.
fn node(id: &str, operation: Operation) -> Node {
    Node { id: id.into(), name: id.into(), operation, appearance: Appearance::default() }
}

/// The nine-point panel (its placement points at `at`, point 1 first; a spline through each row; the loft through the three)
/// with a strip along each row, its ends drawn as `ends` says. The definition, and each row's loop of four curves in the order
/// they run round it (the upper spline from the left, the right end, the lower spline, the left end), front, middle, back.
fn strips(at: [[f64; 3]; 9], ends: Ends) -> (Definition, [[String; 4]; 3]) {
    let mut nodes: Vec<Node> = (1..=9u32)
        .map(|n| Node {
            id: format!("p{n}"),
            name: format!("Placement {n}"),
            operation: Operation::Point {
                host: Host::Adaptive { number: n, frame: Frame::at(at[n as usize - 1]), orients: OrientsTo::Host },
                transform: Transform::default(),
            },
            appearance: Appearance::default(),
        })
        .collect();
    for (id, row) in ["base", "middle", "top"].into_iter().zip(ROWS) {
        nodes.push(node(id, Operation::Spline { points: row.iter().map(|n| format!("p{n}")).collect(), closed: false }));
    }
    nodes.push(node("panel", Operation::Loft { profiles: vec!["base".into(), "middle".into(), "top".into()] }));
    // Over each placement point, on its XY plane: the lower point `Lift` up, the upper one `Top` up.
    for n in 1..=9 {
        for (id, height) in [(format!("lo{n}"), "Lift"), (format!("hi{n}"), "Top")] {
            let transform =
                Transform { offset: [Expr::Number(0.), Expr::Number(0.), Expr::Formula(height.into())], rotation: Default::default() };
            nodes.push(node(&id, Operation::Point { host: Host::Plane { point: format!("p{n}"), plane: Plane::Xy }, transform }));
        }
    }
    let (hi, lo) = (|n: usize| format!("hi{n}"), |n: usize| format!("lo{n}"));
    let end = |from: String, to: String| match ends {
        Ends::Splines => Operation::Spline { points: vec![from, to], closed: false },
        Ends::Lines => Operation::Line { a: from, b: to },
    };
    let mut loops: [[String; 4]; 3] = Default::default();
    for (r, [a, b, c]) in ROWS.into_iter().enumerate() {
        let ids = [format!("upper{r}"), format!("right{r}"), format!("lower{r}"), format!("left{r}")];
        // Both splines drawn from the left, both ends drawn up: walking round the loop runs two of them backwards.
        nodes.push(node(&ids[0], Operation::Spline { points: vec![hi(a), hi(b), hi(c)], closed: false }));
        nodes.push(node(&ids[1], end(lo(c), hi(c))));
        nodes.push(node(&ids[2], Operation::Spline { points: vec![lo(a), lo(b), lo(c)], closed: false }));
        nodes.push(node(&ids[3], end(lo(a), hi(a))));
        loops[r] = ids;
    }
    (Definition { nodes, ..Definition::default() }, loops)
}

/// The app with family `d` loaded as "Strips" and open in its document, its one type's `Lift`, `Depth` and `Top` (`Lift +
/// Depth`) set, in a window wide enough for the view.
fn opened(d: &Definition) -> Harness<'static, BimApp> {
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    let parameters = json!([
        {"name": "Lift", "value": LIFT},
        {"name": "Depth", "value": DEPTH},
        {"name": "Top", "formula": "Lift + Depth"},
    ]);
    let family = json!({"name": "Strips", "category": "generic", "parameters": parameters, "types": {"A": {}}, "adaptive": d});
    h.state_mut().session.execute("family", &family).unwrap();
    h.state_mut().edit_family("Strips");
    h.run();
    let r = evaluation(&h);
    assert!(r.diagnostics.iter().all(|x| x.warning), "the family evaluates: {:?}", r.diagnostics);
    assert_eq!(tool_in_hand(&h), Draw::Modify);
    h
}

/// The family in its document.
fn definition(h: &Harness<BimApp>) -> Definition {
    h.state().active_family().and_then(|e| e.adaptive.clone()).expect("an adaptive family in the editor")
}

/// The family as its document shows it: with its type's values, where its points are.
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

/// What the window shows of what happened: the box over the view's corner (the status), and what the status bar asks for.
fn said(h: &Harness<BimApp>) -> String {
    let status = &h.state().status;
    format!("error {}, {:?}; the status bar asks {:?}", status.error, status.text, h.state().family_prompt())
}

/// Where along curve `id` a click aims: midway along a short one (a strip's end), a quarter of the way along a row (between
/// its first two points); never on a point.
fn aim(r: &Evaluation, id: &str) -> [f64; 3] {
    let Some(Evaluated::Curve { curve }) = r.values.get(id) else { panic!("`{id}` is no curve: {:?}", r.diagnostics) };
    let s = curve.samples();
    let k = if s.len() <= 9 { (s.len() - 1) / 2 } else { (s.len() - 1) / 4 };
    std::array::from_fn(|i| (s[k][i] + s[k + 1][i]) / 2.)
}

/// What a click at `at` (pixels from the view's corner) takes, as the view picks: the nearest point within reach of the pointer,
/// else the nearest curve, else a form; a tool of the Forms panel (`curves`) takes only curves.
fn taken(r: &Evaluation, cam: &Camera, at: (f64, f64), curves: bool) -> Option<String> {
    let screen = |p: [f64; 3]| {
        let (x, y, z) = cam.project(p);
        (x.is_finite() && y.is_finite()).then_some((x, y, z))
    };
    r.pick_all(&screen, at).into_iter().find(|hit| !curves || matches!(hit, Picked::Curve(..))).map(|hit| hit.id().to_owned())
}

/// A click on curve `id` holding `modifiers`, as a user makes it: the view looking from the front and above, centred on a place
/// along the curve away from its points and zoomed in until a click there takes the curve (a point within reach of the pointer
/// is taken before a curve, and a strip's ends are as short as it is thick).
fn click_curve(h: &mut Harness<BimApp>, id: &str, modifiers: Modifiers) {
    let r = evaluation(h);
    let p = aim(&r, id);
    let (cam, curves) = {
        let m = &h.state().active_family().expect("the family's document").modeller;
        (m.camera.expect("the view has been drawn"), matches!(m.tool, Draw::Form { .. }))
    };
    let zoomed = [0.5, 1., 2., 4., 8., 16.]
        .into_iter()
        .map(|scale| Camera { azimuth: -90., elevation: 30., scale, target: p, lens: None, ..cam })
        .find(|c| {
            let (x, y, _) = c.project(p);
            taken(&r, c, (x, y), curves).as_deref() == Some(id)
        })
        .unwrap_or_else(|| panic!("no zoom lets a click take `{id}`"));
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.camera = Some(zoomed);
    }
    h.run();
    let pos = h.state().active_family().unwrap().modeller.screen(p);
    h.hover_at(pos);
    h.run();
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers });
    }
    h.run();
}

/// The curves of `loops` selected with Modify as a user selects them: the first clicked, every other added with Ctrl, a loop at
/// a time. Their ids, in the order clicked.
fn select(h: &mut Harness<BimApp>, loops: &[&[String; 4]]) -> Vec<String> {
    let ids: Vec<String> = loops.iter().flat_map(|l| l.iter().cloned()).collect();
    for (k, id) in ids.iter().enumerate() {
        click_curve(h, id, if k == 0 { Modifiers::NONE } else { Modifiers::CTRL });
    }
    assert_eq!(selected(h), ids, "each click takes its curve");
    ids
}

/// A button of the family document's ribbon, as a user finds it: on the tab in front, else on the Create tab; the topmost of the
/// name.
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

/// The form made after the family had `before` elements, and its mesh as the document shows it; or what the window said.
fn made(h: &Harness<BimApp>, before: usize) -> Result<(Node, Mesh), String> {
    let d = definition(h);
    if d.nodes.len() != before + 1 {
        return Err(format!("{} elements made; {}", d.nodes.len().saturating_sub(before), said(h)));
    }
    let Some(form) = d.nodes.last().cloned() else { return Err("no element".into()) };
    let r = evaluation(h);
    match r.values.get(&form.id) {
        Some(Evaluated::Form { mesh, .. }) => Ok((form, mesh.clone())),
        other => Err(format!("`{}` is no form: {other:?} {:?}; {}", form.id, r.diagnostics, said(h))),
    }
}

/// The ids of each profile of loft `form`, in order.
fn profiles(form: &Node) -> Vec<Vec<String>> {
    match &form.operation {
        Operation::Loft { profiles } => profiles.iter().map(|c| c.ids().to_vec()).collect(),
        other => panic!("`{}` is no loft: {other:?}", form.id),
    }
}

/// The highest place mesh `m` has over plan point (`x`, `y`), if it covers it.
fn height_over(m: &Mesh, x: f64, y: f64) -> Option<f64> {
    m.triangles()
        .into_iter()
        .filter_map(|[a, b, c]| {
            let d = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            if d.abs() < 1e-9 {
                return None;
            }
            let u = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / d;
            let v = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / d;
            let z = a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]);
            (u >= -1e-9 && v >= -1e-9 && u + v <= 1. + 1e-9).then_some(z)
        })
        .max_by(f64::total_cmp)
}

/// A loft through his strips (the points dragged along the level, the ends two-point splines), made as Revit makes it: one
/// closed solid through the loops in the order picked, as thick as they are, the form made selected and Modify in hand.
fn assert_his_loft(h: &Harness<BimApp>, before: usize, loops: &[&[String; 4]]) {
    let (loft, mesh) = made(h, before).unwrap_or_else(|e| panic!("no loft through the strips: {e}"));
    let expected: Vec<Vec<String>> = loops.iter().map(|l| l.to_vec()).collect();
    assert_eq!(profiles(&loft), expected, "a profile for each loop, in the order picked");
    assert!(mesh.closed, "a closed solid");
    // As thick as the strips are, all the way: between their lower and upper edges, which stand level.
    let (low, high) = mesh.vertices.iter().fold((f64::MAX, f64::MIN), |(l, u), v| (l.min(v[2]), u.max(v[2])));
    assert!(low > LIFT - 0.5 && high < LIFT + DEPTH + 0.5, "between the strips' edges: {low}..{high}");
    // Over the panel the strips span, front to back: about the grid's 2400 by 2400, its points dragged a little out or in.
    let volume = mesh.signed_volume().abs() / (DEPTH * 2400. * 2400.);
    assert!((0.8..1.3).contains(&volume), "{volume} times the grid's area by the strips' thickness");
    assert_eq!(selected(h), vec![loft.id.clone()], "the loft made is selected");
    assert_eq!(tool_in_hand(h), Draw::Modify);
    assert!(!h.state().status.error, "{}", said(h));
}

#[test]
fn the_twelve_curves_selected_a_loop_at_a_time_join_into_three_closed_loops_front_middle_back() {
    // What the Loft takes is right: the selection is the twelve curves, which make three closed runs in the order picked.
    let (d, loops) = strips(DRAGGED, Ends::Splines);
    let mut h = opened(&d);
    let ids = select(&mut h, &[&loops[0], &loops[1], &loops[2]]);
    let groups = chain::groups(&ids, &evaluation(&h)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(groups.iter().map(|g| (g.curves.clone(), g.closed)).collect::<Vec<_>>(), loops.map(|l| (l.to_vec(), true)).to_vec());
}

#[test]
fn twelve_curves_of_three_strips_selected_a_loop_at_a_time_and_loft_make_one_closed_solid_through_them() {
    let (d, loops) = strips(DRAGGED, Ends::Splines);
    let mut h = opened(&d);
    select(&mut h, &[&loops[0], &loops[1], &loops[2]]);
    let before = definition(&h).nodes.len();
    ribbon(&mut h, "Loft");
    assert_his_loft(&h, before, &[&loops[0], &loops[1], &loops[2]]);
}

#[test]
fn the_loft_tool_with_the_twelve_curves_picked_and_finish_makes_one_closed_solid_through_the_three_strips() {
    let (d, loops) = strips(DRAGGED, Ends::Splines);
    let mut h = opened(&d);
    let before = definition(&h).nodes.len();
    ribbon(&mut h, "Loft");
    assert_eq!(tool_in_hand(&h), Draw::Form { form: Form::Loft, void: false, first: None }, "{}", said(&h));
    assert_eq!(h.state().family_prompt(), Some("Select the curves, then press Enter or Finish; Escape cancels."));
    for id in loops.iter().flatten() {
        click_curve(&mut h, id, Modifiers::NONE);
    }
    assert_eq!(selected(&h), loops.concat(), "each click picks its curve");
    ribbon(&mut h, "Finish");
    assert_his_loft(&h, before, &[&loops[0], &loops[1], &loops[2]]);
}

#[test]
fn the_loft_tool_with_the_twelve_curves_picked_and_enter_makes_one_closed_solid_through_the_three_strips() {
    let (d, loops) = strips(DRAGGED, Ends::Splines);
    let mut h = opened(&d);
    let before = definition(&h).nodes.len();
    ribbon(&mut h, "Loft");
    for id in loops.iter().flatten() {
        click_curve(&mut h, id, Modifiers::NONE);
    }
    assert_eq!(selected(&h), loops.concat(), "each click picks its curve");
    key(&mut h, Key::Enter);
    assert_his_loft(&h, before, &[&loops[0], &loops[1], &loops[2]]);
}

#[test]
fn create_form_of_the_twelve_curves_selected_makes_one_closed_solid_through_the_three_strips() {
    // Revit's Create Form, which takes three closed loops selected for a loft through them. The window's adaptive family editor
    // has a button for each form instead; Create Form is the core's, called here on the curves selected in the window, as
    // another front end calls it.
    let (d, loops) = strips(DRAGGED, Ends::Splines);
    let mut h = opened(&d);
    let ids = select(&mut h, &[&loops[0], &loops[1], &loops[2]]);
    let ed = h.state_mut().active_family_mut().unwrap();
    let (values, project) = (ed.values(), ed.project());
    let form = ed.adaptive.as_mut().unwrap().create_form_in(&values, project, &ids, 1000., false);
    let id = form.unwrap_or_else(|e| panic!("Create Form makes nothing: {e}"));
    h.run();
    let form = definition(&h).nodes.into_iter().find(|n| n.id == id).unwrap();
    assert_eq!(profiles(&form), loops.map(|l| l.to_vec()).to_vec(), "a loft through the three loops, in the order picked");
    match evaluation(&h).values.get(&id) {
        Some(Evaluated::Form { mesh, .. }) => assert!(mesh.closed, "a closed solid"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn two_of_the_strips_selected_and_loft_make_one_closed_solid_between_them() {
    // The front and the back strips alone, eight curves: what the loft does with each loop, whatever the third.
    let (d, loops) = strips(DRAGGED, Ends::Splines);
    let mut h = opened(&d);
    select(&mut h, &[&loops[0], &loops[2]]);
    let before = definition(&h).nodes.len();
    ribbon(&mut h, "Loft");
    assert_his_loft(&h, before, &[&loops[0], &loops[2]]);
}

#[test]
fn a_loft_of_the_strips_that_cannot_be_made_says_why_in_the_window_and_leaves_the_curves_selected() {
    // Revit says why a form can't be made in a warning the user sees. A loft made has nothing to say; one refused says why.
    let (d, loops) = strips(DRAGGED, Ends::Splines);
    let mut h = opened(&d);
    let ids = select(&mut h, &[&loops[0], &loops[1], &loops[2]]);
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    if definition(&h).nodes.len() > before.nodes.len() {
        return;
    }
    let (error, text) = (h.state().status.error, h.state().status.text.clone());
    assert!(error && !text.is_empty(), "nothing made and nothing said: {}", said(&h));
    assert!(h.query_by_label_contains(&text).is_some(), "the reason is shown over the view: {text}");
    assert_eq!(definition(&h), before, "nothing changed");
    assert_eq!(selected(&h), ids, "the curves stay selected, to try again");
    assert_eq!(tool_in_hand(&h), Draw::Modify);
}

#[test]
fn the_loft_tool_that_cannot_loft_the_strips_says_why_in_the_window_and_keeps_the_curves_picked() {
    // The same with the Loft tool, its curves picked and Enter pressed: the reason shown, the tool still in hand with them.
    let (d, loops) = strips(DRAGGED, Ends::Splines);
    let mut h = opened(&d);
    let before = definition(&h);
    ribbon(&mut h, "Loft");
    for id in loops.iter().flatten() {
        click_curve(&mut h, id, Modifiers::NONE);
    }
    key(&mut h, Key::Enter);
    if definition(&h).nodes.len() > before.nodes.len() {
        return;
    }
    let (error, text) = (h.state().status.error, h.state().status.text.clone());
    assert!(error && !text.is_empty(), "nothing made and nothing said: {}", said(&h));
    assert!(h.query_by_label_contains(&text).is_some(), "the reason is shown over the view: {text}");
    assert_eq!(definition(&h), before, "nothing changed");
    assert_eq!(selected(&h), loops.concat(), "the curves stay picked, to try again");
    assert_eq!(tool_in_hand(&h), Draw::Form { form: Form::Loft, void: false, first: None });
}

/// The strips on placement points `at`, their ends drawn as `ends` says, lofted as a user lofts them, the twelve curves selected
/// a loop at a time and the Forms panel's Loft pressed: a closed solid through the three, in the order picked, as thick as they
/// are over the panel they span.
fn assert_lofts(at: [[f64; 3]; 9], ends: Ends) {
    let (d, loops) = strips(at, ends);
    let mut h = opened(&d);
    select(&mut h, &[&loops[0], &loops[1], &loops[2]]);
    let before = definition(&h).nodes.len();
    ribbon(&mut h, "Loft");
    let (loft, mesh) = made(&h, before).unwrap_or_else(|e| panic!("no loft through the strips: {e}"));
    assert_eq!(profiles(&loft), loops.map(|l| l.to_vec()).to_vec());
    assert!(mesh.closed, "a closed solid");
    // Each strip is `Depth` thick upright, so the solid is too, over about the grid's 2400 by 2400.
    let volume = mesh.signed_volume().abs() / (DEPTH * 2400. * 2400.);
    assert!((0.8..1.3).contains(&volume), "{volume} times the grid's area by the strips' thickness");
}

#[test]
fn three_strips_on_rows_dragged_and_raised_loft_to_one_closed_solid() {
    assert_lofts(RAISED, Ends::Splines);
}

#[test]
fn three_strips_on_rows_dragged_and_nudged_up_and_down_loft_to_one_closed_solid() {
    assert_lofts(NUDGED, Ends::Splines);
}

#[test]
fn three_strips_ended_by_lines_on_rows_dragged_and_nudged_loft_to_one_closed_solid() {
    // Each end a line, through its two points alone, where a two-point spline is drawn as nine points in a row.
    assert_lofts(NUDGED, Ends::Lines);
}

#[test]
fn three_strips_ended_by_lines_on_rows_dragged_along_the_level_loft_to_one_closed_solid() {
    // His strips with each end a line: whatever the ends, each strip stands on a level row bowed in plan.
    assert_lofts(DRAGGED, Ends::Lines);
}

#[test]
fn three_flat_strips_on_the_grid_as_it_stands_loft_to_one_closed_solid() {
    // The same strips with the grid as the nine-point panel has it: each row straight, each strip flat in its vertical plane.
    // The loft is the box 2400 by 2400 by the strips' thickness.
    let (d, loops) = strips(GRID, Ends::Splines);
    let mut h = opened(&d);
    select(&mut h, &[&loops[0], &loops[1], &loops[2]]);
    let before = definition(&h).nodes.len();
    ribbon(&mut h, "Loft");
    let (loft, mesh) = made(&h, before).unwrap_or_else(|e| panic!("no loft through the flat strips: {e}"));
    assert_eq!(profiles(&loft), loops.map(|l| l.to_vec()).to_vec());
    assert!(mesh.closed, "a closed solid");
    let volume = mesh.signed_volume().abs();
    assert!((volume / (2400. * 2400. * DEPTH) - 1.).abs() < 0.01, "{volume}");
}

#[test]
fn a_loft_through_three_strips_passes_smoothly_through_the_middle_one() {
    // Flat strips on an arch from front to back, the middle one 400 higher, each a loop of four splines as he draws them: the
    // loft runs through the three as one smooth form, rising over the gap between two strips as the arch does, not straight
    // from one to the next with a fold at the middle one.
    let (d, loops) = strips(ARCHED, Ends::Splines);
    let mut h = opened(&d);
    select(&mut h, &[&loops[0], &loops[1], &loops[2]]);
    let before = definition(&h).nodes.len();
    ribbon(&mut h, "Loft");
    let (_, mesh) = made(&h, before).unwrap_or_else(|e| panic!("no loft through the arched strips: {e}"));
    let top = |y: f64| height_over(&mesh, 1150., y).unwrap_or_else(|| panic!("the loft covers y {y}"));
    // Straight between the front strip and the middle one, its top at y 600 is midway between its tops at 5 and 1195.
    let rise = top(600.) - (top(5.) + top(1195.)) / 2.;
    assert!(rise > 30., "it rises over the gap as the arch does, not straight: {rise} mm over the chord");
}
