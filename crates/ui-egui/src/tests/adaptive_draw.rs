//! The adaptive family editor's Draw panel draws as the project's: Rectangle and Inscribed Polygon make a reference point at
//! each corner and a line from each corner to the next, one closed loop the Forms take; Spline Through Points makes a spline
//! through the points clicked. Their buttons, tips, prompts and Options Bar are the project's Draw panel's
//! (`adaptive_draw.rs`). Each test starts with nothing selected: with two points selected, Spline Through Points is on the
//! contextual tab as well.

use super::*;
use crate::adaptive_view::Draw;
use bimcraft_core::adaptive::{Definition, Evaluated, Operation};
use bimcraft_core::draw::Shape;
use bimcraft_core::family::{Category, Expr};
use egui_kittest::kittest::NodeT;

/// The app with a new family open on its Adaptive tab, made adaptive, on a screen wide enough for the view.
fn modelling() -> Harness<'static, BimApp> {
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    h.state_mut().new_family(Category::Generic);
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.adaptive = Some(Definition::default());
    }
    h.run();
    h
}

fn definition(h: &Harness<BimApp>) -> Definition {
    h.state().active_family().and_then(|e| e.adaptive.clone()).expect("an adaptive family in the editor")
}

/// The tool in the modelling view's hand.
fn in_hand(h: &Harness<BimApp>) -> Draw {
    h.state().active_family().map(|e| e.modeller.tool.clone()).unwrap_or_default()
}

fn selection(h: &Harness<BimApp>) -> Vec<String> {
    h.state().active_family().map(|e| e.modeller.selection.clone()).unwrap_or_default()
}

/// What the status bar asks for.
fn asks(h: &Harness<BimApp>) -> &'static str {
    h.state().family_prompt().unwrap_or_default()
}

/// A click in the modelling view at model point `p`.
fn click_model(h: &mut Harness<BimApp>, p: [f64; 3]) {
    let pos = h.state().active_family().map(|e| e.modeller.screen(p)).unwrap();
    click_at(h, pos);
}

/// The Draw panel's tools, on the Create tab.
const DRAW: [&str; 8] =
    ["Line", "Rectangle", "Inscribed Polygon", "Circle", "Center-ends Arc", "Ellipse", "Spline Through Points", "Point Element"];

/// A button of the family document's ribbon (or the title bar's Undo), as a user finds it: the Draw panel's on the Create tab, the
/// rest on the tab in front, else on the Create tab.
fn tool(h: &mut Harness<BimApp>, label: &str) {
    let topmost = |h: &Harness<BimApp>, label: &str| {
        h.get_all_by_label(label).map(|n| n.rect().center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no {label}"))
    };
    if DRAW.contains(&label) || h.query_all_by_label(label).next().is_none() {
        let tab = topmost(h, "Create");
        click_at(h, tab);
    }
    let at = topmost(h, label);
    click_at(h, at);
}

/// The lines of `d`, in the order they were made.
fn lines(d: &Definition) -> Vec<String> {
    d.nodes.iter().filter(|n| matches!(n.operation, Operation::Line { .. })).map(|n| n.id.clone()).collect()
}

fn points(d: &Definition) -> usize {
    d.nodes.iter().filter(|n| matches!(n.operation, Operation::Point { .. })).count()
}

/// The corner each of `lines` starts from, and where it is.
fn corners(d: &Definition, lines: &[String]) -> Vec<(String, [f64; 3])> {
    let r = d.evaluate(&Default::default(), &d.preview);
    lines
        .iter()
        .map(|id| match d.nodes.iter().find(|n| &n.id == id).map(|n| &n.operation) {
            Some(Operation::Line { a, .. }) => (a.clone(), r.origin(a).unwrap_or_else(|| panic!("`{a}` is no point"))),
            other => panic!("`{id}` is no line: {other:?}"),
        })
        .collect()
}

/// Whether `a` is where `b` is, as near as a click on the screen lands.
fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 10.)
}

#[test]
fn rectangle_by_two_clicks_is_selected_and_extrudes() {
    let mut h = modelling();
    tool(&mut h, "Rectangle");
    assert_eq!(in_hand(&h), Draw::Shape { shape: Shape::Rectangle, clicks: Vec::new() });
    click_model(&mut h, [0., 0., 0.]);
    assert!(definition(&h).nodes.is_empty(), "nothing until the opposite corner");
    click_model(&mut h, [2000., 1500., 0.]);
    let d = definition(&h);
    let made = lines(&d);
    assert_eq!((points(&d), made.len()), (4, 4), "four corners and four lines: {:?}", d.nodes);
    assert_eq!(selection(&h), made, "the lines drawn are selected");
    assert_eq!(in_hand(&h), Draw::Shape { shape: Shape::Rectangle, clicks: Vec::new() }, "the tool stays in hand");
    let at: Vec<[f64; 3]> = corners(&d, &made).into_iter().map(|(_, p)| p).collect();
    for (p, want) in at.iter().zip([[0., 0., 0.], [2000., 0., 0.], [2000., 1500., 0.], [0., 1500., 0.]]) {
        assert!(near(*p, want), "{at:?}");
    }
    // Extrusion of the lines selected: one form of the one loop, as deep as the Options Bar's Depth.
    tool(&mut h, "Extrusion");
    let d = definition(&h);
    let r = d.evaluate(&Default::default(), &d.preview);
    let forms: Vec<&str> = d.nodes.iter().filter(|n| matches!(n.operation, Operation::Extrude { .. })).map(|n| n.id.as_str()).collect();
    assert_eq!(forms.len(), 1, "{:?}", d.nodes);
    let Some(Evaluated::Form { mesh, .. }) = r.values.get(forms[0]) else { panic!("no form: {:?}", r.diagnostics) };
    assert!(mesh.closed);
    let depth = h.state().active_family().map(|e| e.modeller.depth).unwrap_or_default();
    let volume = (at[2][0] - at[0][0]).abs() * (at[2][1] - at[0][1]).abs() * depth;
    assert!((mesh.signed_volume().abs() - volume).abs() < 1e-6 * volume, "{} of {volume}", mesh.signed_volume());
}

#[test]
fn rectangle_takes_a_point_clicked() {
    let mut h = modelling();
    tool(&mut h, "Point Element");
    click_model(&mut h, [0., 0., 0.]);
    let point = definition(&h).nodes[0].id.clone();
    tool(&mut h, "Rectangle");
    click_model(&mut h, [0., 0., 0.]);
    click_model(&mut h, [2000., 1500., 0.]);
    let d = definition(&h);
    assert_eq!((points(&d), lines(&d).len()), (1 + 3, 4), "no second point where the first was clicked: {:?}", d.nodes);
    assert_eq!(corners(&d, &lines(&d))[0].0, point, "the point clicked is the first corner");
}

#[test]
fn escape_after_one_corner_leaves_nothing_then_puts_the_tool_down() {
    let mut h = modelling();
    tool(&mut h, "Rectangle");
    click_model(&mut h, [0., 0., 0.]);
    assert!(matches!(in_hand(&h), Draw::Shape { ref clicks, .. } if clicks.len() == 1), "{:?}", in_hand(&h));
    key(&mut h, Key::Escape);
    assert_eq!(in_hand(&h), Draw::Shape { shape: Shape::Rectangle, clicks: Vec::new() }, "the corner let go, the tool kept");
    assert!(definition(&h).nodes.is_empty());
    key(&mut h, Key::Escape);
    assert_eq!(in_hand(&h), Draw::Modify);
    assert!(definition(&h).nodes.is_empty());
}

#[test]
fn inscribed_polygon_reads_sides_from_the_options_bar() {
    let mut h = modelling();
    tool(&mut h, "Inscribed Polygon");
    type_into(&mut h, "Sides:", "5");
    click_model(&mut h, [-1000., 0., 0.]);
    click_model(&mut h, [-1000., 1000., 0.]);
    let d = definition(&h);
    assert_eq!((points(&d), lines(&d).len()), (5, 5), "a pentagon: {:?}", d.nodes);
    let first = corners(&d, &lines(&d))[0].1;
    assert!(near(first, [-1000., 1000., 0.]), "a corner where clicked: {first:?}");
    // As the project's Options Bar reads it, a polygon has three sides at the least: "2" draws a triangle.
    type_into(&mut h, "Sides:", "2");
    click_model(&mut h, [1200., 0., 0.]);
    click_model(&mut h, [1200., 1000., 0.]);
    let d = definition(&h);
    assert_eq!((points(&d), lines(&d).len()), (5 + 3, 5 + 3), "a triangle: {:?}", d.nodes);
    assert!(!h.state().status.error, "{}", h.state().status.text);
}

#[test]
fn inscribed_polygon_with_radius_is_one_click() {
    let mut h = modelling();
    tool(&mut h, "Inscribed Polygon");
    press(&mut h, "Radius:");
    type_role(&mut h, Role::TextInput, "Radius", "600");
    assert_eq!(asks(&h), "Click the centre.");
    click_model(&mut h, [0., 0., 0.]);
    let d = definition(&h);
    assert_eq!((points(&d), lines(&d).len()), (6, 6), "Sides as the project's Options Bar begins: {:?}", d.nodes);
    let first = corners(&d, &lines(&d))[0].1;
    assert!(near(first, [600., 0., 0.]), "the first corner along the work plane's X: {first:?}");
}

#[test]
fn radius_ticked_after_the_centre_asks_for_the_centre_again() {
    let mut h = modelling();
    tool(&mut h, "Inscribed Polygon");
    click_model(&mut h, [-1000., 0., 0.]);
    assert_eq!(asks(&h), "Click where a corner goes. Esc cancels.");
    // With Radius the centre alone makes it: the one clicked before is let go, so the prompt and the preview say what the next
    // click makes.
    press(&mut h, "Radius:");
    type_role(&mut h, Role::TextInput, "Radius", "600");
    assert_eq!(in_hand(&h), Draw::Shape { shape: Shape::Inscribed, clicks: Vec::new() });
    assert_eq!(asks(&h), "Click the centre.");
    click_model(&mut h, [1000., 0., 0.]);
    let d = definition(&h);
    assert_eq!((points(&d), lines(&d).len()), (6, 6), "one hexagon: {:?}", d.nodes);
    let first = corners(&d, &lines(&d))[0].1;
    assert!(near(first, [1600., 0., 0.]), "round the centre clicked last: {first:?}");
}

#[test]
fn spline_through_points_from_the_gallery() {
    let mut h = modelling();
    tool(&mut h, "Spline Through Points");
    assert_eq!(in_hand(&h), Draw::Through(Vec::new()));
    for p in [[-1000., 0., 0.], [0., 800., 0.], [1000., 0., 0.]] {
        click_model(&mut h, p);
    }
    assert_eq!(points(&definition(&h)), 3);
    assert_eq!(definition(&h).nodes.len(), 3, "a point at each click, the spline once it is finished");
    key(&mut h, Key::Enter);
    let d = definition(&h);
    let spline = |d: &Definition, closed: bool| {
        d.nodes
            .iter()
            .find_map(|n| match &n.operation {
                Operation::Spline { points, closed: c } if *c == closed => Some((n.id.clone(), points.len())),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no spline, closed {closed}: {:?}", d.nodes))
    };
    let (open, through) = spline(&d, false);
    assert_eq!(through, 3);
    assert_eq!(selection(&h), vec![open], "the spline drawn is selected");
    assert_eq!(in_hand(&h), Draw::Through(Vec::new()), "the tool stays in hand");
    // The first point clicked again closes it.
    let first = [-1000., -1200., 0.];
    for p in [first, [0., -600., 0.], [1000., -1200., 0.], first] {
        click_model(&mut h, p);
    }
    let d = definition(&h);
    let (closed, through) = spline(&d, true);
    assert_eq!(through, 3, "three points, the first not twice");
    assert_eq!(points(&d), 6);
    assert_eq!(selection(&h), vec![closed]);
}

#[test]
fn the_status_bar_says_each_click() {
    let mut h = modelling();
    tool(&mut h, "Rectangle");
    assert_eq!(asks(&h), "Click a corner of the rectangle.");
    click_model(&mut h, [0., 0., 0.]);
    assert_eq!(asks(&h), "Click the opposite corner. Esc cancels.");
    tool(&mut h, "Inscribed Polygon");
    assert_eq!(asks(&h), "Click the centre.");
    click_model(&mut h, [0., 0., 0.]);
    assert_eq!(asks(&h), "Click where a corner goes. Esc cancels.");
    tool(&mut h, "Spline Through Points");
    assert_eq!(asks(&h), "Click points or the work plane; click the first point again to close the profile.");
    click_model(&mut h, [0., 0., 0.]);
    assert_eq!(asks(&h), "Click the next point; the first again closes the profile; Enter or Escape finishes it open.");
}

#[test]
fn one_undo_takes_back_the_whole_rectangle() {
    let mut h = modelling();
    tool(&mut h, "Rectangle");
    click_model(&mut h, [0., 0., 0.]);
    click_model(&mut h, [2000., 1500., 0.]);
    assert_eq!(definition(&h).nodes.len(), 8);
    tool(&mut h, "Undo");
    assert!(definition(&h).nodes.is_empty(), "corners and lines in one step: {:?}", definition(&h).nodes);
}

#[test]
fn keys_typed_in_sides_stay_in_the_field() {
    let mut h = modelling();
    tool(&mut h, "Inscribed Polygon");
    click_model(&mut h, [0., 0., 0.]);
    click_model(&mut h, [0., 1000., 0.]);
    let made = selection(&h);
    assert_eq!(made.len(), 6, "the polygon drawn is selected");
    // Delete takes a digit out of the field, the pointer still over the view: never the lines selected.
    type_into(&mut h, "Sides:", "5");
    key(&mut h, Key::Delete);
    assert_eq!(lines(&definition(&h)), made, "Delete in Sides left the lines alone");
    // Escape leaves the field: the centre clicked is kept, and the tool.
    click_model(&mut h, [-1200., 0., 0.]);
    type_into(&mut h, "Sides:", "5");
    key(&mut h, Key::Escape);
    assert!(matches!(in_hand(&h), Draw::Shape { ref clicks, .. } if clicks.len() == 1), "{:?}", in_hand(&h));
    // The next Escape, over the view, is the tool's.
    key(&mut h, Key::Escape);
    assert_eq!(in_hand(&h), Draw::Shape { shape: Shape::Inscribed, clicks: Vec::new() });
}

#[test]
fn escape_out_of_picking_a_plane_keeps_the_shape_begun() {
    let mut h = modelling();
    tool(&mut h, "Rectangle");
    click_model(&mut h, [0., 0., 0.]);
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.picking_plane = true;
    }
    key(&mut h, Key::Escape);
    assert_eq!(h.state().active_family().map(|e| e.modeller.picking_plane), Some(false), "Escape gives up the pick");
    assert!(matches!(in_hand(&h), Draw::Shape { ref clicks, .. } if clicks.len() == 1), "and only that: {:?}", in_hand(&h));
}

#[test]
fn undo_in_a_spline_never_leaves_a_point_twice_in_a_row() {
    let mut h = modelling();
    tool(&mut h, "Point Element");
    click_model(&mut h, [0., 0., 0.]);
    let first = definition(&h).nodes[0].id.clone();
    tool(&mut h, "Spline Through Points");
    for p in [[0., 0., 0.], [1000., 0., 0.], [0., 0., 0.]] {
        click_model(&mut h, p);
    }
    assert!(matches!(in_hand(&h), Draw::Through(ref p) if p.len() == 3), "{:?}", in_hand(&h));
    tool(&mut h, "Undo");
    assert_eq!(in_hand(&h), Draw::Through(vec![first]), "the point between gone, the first is there once");
    key(&mut h, Key::Enter);
    assert_eq!(definition(&h).nodes.len(), 1, "no spline of one point: {:?}", definition(&h).nodes);
}

#[test]
fn a_click_that_works_clears_the_error_before_it() {
    let mut h = modelling();
    tool(&mut h, "Inscribed Polygon");
    type_into(&mut h, "Sides:", "x");
    click_model(&mut h, [0., 0., 0.]);
    assert!(h.state().status.error, "Sides can't be read: {}", h.state().status.text);
    type_into(&mut h, "Sides:", "5");
    click_model(&mut h, [0., 0., 0.]);
    assert!(!h.state().status.error, "{}", h.state().status.text);
}

/// The one curve of `d` that is no line, and what it is.
fn curve(d: &Definition) -> (String, Operation) {
    let curves: Vec<_> = d.nodes.iter().filter(|n| n.is_curve()).collect();
    assert_eq!(curves.len(), 1, "{:?}", d.nodes);
    (curves[0].id.clone(), curves[0].operation.clone())
}

#[test]
fn a_circle_by_two_clicks_extrudes_and_its_radius_is_tied_to_a_parameter() {
    let mut h = modelling();
    tool(&mut h, "Circle");
    assert_eq!(in_hand(&h), Draw::Shape { shape: Shape::Circle, clicks: Vec::new() });
    assert_eq!(asks(&h), "Click the centre.");
    click_model(&mut h, [0., 0., 0.]);
    assert_eq!(asks(&h), "Click a point on the circle. Esc cancels.");
    click_model(&mut h, [1000., 0., 0.]);
    let d = definition(&h);
    let (id, made) = curve(&d);
    assert_eq!((points(&d), selection(&h)), (1, vec![id.clone()]), "a point at its centre, the circle selected");
    assert!(matches!(made, Operation::Circle { radius: Expr::Number(r), .. } if (r - 1000.).abs() < 10.), "{made:?}");
    assert_eq!(in_hand(&h), Draw::Shape { shape: Shape::Circle, clicks: Vec::new() }, "the tool stays in hand");
    key(&mut h, Key::Escape);
    assert_eq!(in_hand(&h), Draw::Modify, "Escape with nothing clicked puts the tool down");
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.selection = vec![id.clone()];
    }
    h.run();
    // Properties > Dimensions: the radius typed, then tied to a new parameter.
    type_role(&mut h, Role::TextInput, "Radius", "400");
    assert!(matches!(curve(&definition(&h)).1, Operation::Circle { radius: Expr::Number(r), .. } if r == 400.));
    let label = "Associate Family Parameter: Radius";
    h.get_by_label(label).scroll_to_me();
    h.run();
    press(&mut h, label);
    press(&mut h, "New Parameter");
    type_into(&mut h, "Name:", "Pipe Radius");
    press(&mut h, "OK");
    press(&mut h, "OK");
    assert!(matches!(curve(&definition(&h)).1, Operation::Circle { radius: Expr::Formula(f), .. } if f == "Pipe Radius"));
    tool(&mut h, "Extrusion");
    let d = definition(&h);
    assert_eq!(d.nodes.iter().filter(|n| n.is_form()).count(), 1, "{:?}", d.nodes);
    assert!(!h.state().status.error, "{}", h.state().status.text);
}

#[test]
fn a_circle_with_radius_set_is_one_click() {
    let mut h = modelling();
    tool(&mut h, "Circle");
    press(&mut h, "Radius:");
    type_role(&mut h, Role::TextInput, "Radius", "600");
    click_model(&mut h, [0., 0., 0.]);
    assert!(matches!(curve(&definition(&h)).1, Operation::Circle { radius: Expr::Number(r), .. } if r == 600.));
}

#[test]
fn a_center_ends_arc_starts_at_the_point_clicked() {
    let mut h = modelling();
    tool(&mut h, "Point Element");
    click_model(&mut h, [1000., 0., 0.]);
    let point = definition(&h).nodes[0].id.clone();
    tool(&mut h, "Center-ends Arc");
    assert_eq!(asks(&h), "Click the arc's centre.");
    click_model(&mut h, [0., 0., 0.]);
    click_model(&mut h, [1000., 0., 0.]);
    assert_eq!(definition(&h).nodes.len(), 1, "nothing until its end");
    click_model(&mut h, [0., 1000., 0.]);
    let d = definition(&h);
    let (id, made) = curve(&d);
    assert!(matches!(made, Operation::Arc { ref start, .. } if *start == point), "{made:?}");
    assert_eq!((points(&d), selection(&h)), (3, vec![id]));
    // Ends in one line from the centre make nothing: said, the click taken back, the others kept.
    click_model(&mut h, [0., 0., 0.]);
    click_model(&mut h, [800., 0., 0.]);
    click_model(&mut h, [800., 0., 0.]);
    assert!(h.state().status.error);
    assert_eq!(definition(&h), d);
    assert!(matches!(in_hand(&h), Draw::Shape { ref clicks, .. } if clicks.len() == 2), "{:?}", in_hand(&h));
}

#[test]
fn an_ellipse_by_three_clicks_has_its_two_radii_in_properties() {
    let mut h = modelling();
    tool(&mut h, "Ellipse");
    for p in [[0., 0., 0.], [1200., 0., 0.], [0., 500., 0.]] {
        click_model(&mut h, p);
    }
    let (id, made) = curve(&definition(&h));
    let sizes = |made: &Operation| match made {
        Operation::Ellipse { radii: [Expr::Number(a), Expr::Number(b)], rotation: Expr::Number(turn), .. } => [*a, *b, *turn],
        other => panic!("{other:?}"),
    };
    let [a, b, turn] = sizes(&made);
    assert!((a - 1200.).abs() < 10. && (b - 500.).abs() < 10. && turn.abs() < 1., "{made:?}");
    key(&mut h, Key::Escape);
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.selection = vec![id];
    }
    h.run();
    type_role(&mut h, Role::TextInput, "Radius Y", "700");
    type_role(&mut h, Role::TextInput, "Rotation", "30");
    let [_, b, turn] = sizes(&curve(&definition(&h)).1);
    assert_eq!((b, turn), (700., 30.));
}

#[test]
fn the_tools_still_grey_say_so() {
    let h = modelling();
    let greyed = |label: &str| {
        let found: Vec<bool> = h.get_all_by_label(label).map(|n| n.accesskit_node().is_disabled()).collect();
        assert!(!found.is_empty(), "no {label}");
        found.iter().all(|grey| *grey)
    };
    for label in DRAW {
        assert!(!greyed(label), "{label} draws");
    }
    for label in ["Spline", "Pick Lines", "Pick Faces"] {
        assert!(greyed(label), "{label} is not in BIMCraft yet");
    }
}
