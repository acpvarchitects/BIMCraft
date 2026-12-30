//! An adaptive family modelled in the Family Editor's view as in Revit's: points clicked on the work plane, a closed profile
//! drawn through them, a solid form made of it, the points made adaptive in order, a point dragged by its gizmo, and the
//! family applied to the project.

use super::*;
use crate::adaptive_view::{Draw, Form};
use bimcraft_core::adaptive::{Definition, Evaluated, Host, Operation};
use bimcraft_core::family::Category;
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

/// A click in the modelling view at model point `p`, holding `modifiers`.
fn click_model(h: &mut Harness<BimApp>, p: [f64; 3], modifiers: Modifiers) {
    let pos = h.state().active_family().map(|e| e.modeller.screen(p)).unwrap();
    h.hover_at(pos);
    h.run();
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers });
    }
    h.run();
}

/// The Forms panel's tools, on the Create tab and on the contextual tab while lines are selected or one of them is in hand.
const FORMS: [&str; 7] = ["Extrusion", "Patch", "Loft", "Sweep", "Revolve", "Swept Blend", "Void Forms"];

/// A button of the family document's ribbon (or the title bar's Undo), as a user finds it: Point and Line on the Create tab,
/// a form on the tab in front or else on the Create tab, a void one (Void Extrusion…) from Void Forms' list, the rest on the tab
/// in front. Of two of a name, the ribbon's: the Modify tool under the Modify tab, Delete over the Delete of the element's
/// Properties.
fn tool(h: &mut Harness<BimApp>, label: &str) {
    let lowest = |h: &Harness<BimApp>, label: &str| {
        h.get_all_by_label(label).map(|n| n.rect().center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no {label}"))
    };
    let topmost = |h: &Harness<BimApp>, label: &str| {
        h.get_all_by_label(label).map(|n| n.rect().center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no {label}"))
    };
    let label = if label == "Point" { "Point Element" } else { label };
    let void = label.starts_with("Void ") && label != "Void Forms";
    let button = if void { "Void Forms" } else { label };
    let form = FORMS.contains(&button);
    if matches!(label, "Point Element" | "Line") || (form && h.query_all_by_label(button).next().is_none()) {
        let tab = topmost(h, "Create");
        click_at(h, tab);
    }
    if void {
        let at = topmost(h, "Void Forms");
        click_at(h, at);
        h.get_by_label(label).click();
        h.run();
        return;
    }
    let at = if label == "Modify" { lowest(h, label) } else { topmost(h, label) };
    click_at(h, at);
}

const CORNERS: [[f64; 3]; 4] = [[0., 0., 0.], [2000., 0., 0.], [2000., 1500., 0.], [0., 1500., 0.]];

/// The four corners clicked with Point, then a closed profile drawn through them with Line.
fn four_points_and_a_profile(h: &mut Harness<BimApp>) {
    // The view fits what there is when it first shows: an empty family, round the work plane's origin.
    tool(h, "Point");
    for p in CORNERS {
        click_model(h, p, Modifiers::NONE);
    }
    tool(h, "Line");
    for p in CORNERS.iter().chain(&CORNERS[..1]) {
        click_model(h, *p, Modifiers::NONE);
    }
}

#[test]
fn points_clicked_on_the_work_plane_and_a_closed_profile_through_them_make_a_solid_form() {
    let mut h = modelling();
    four_points_and_a_profile(&mut h);
    let d = definition(&h);
    let r = d.evaluate(&Default::default(), &d.preview);
    let points: Vec<[f64; 3]> = r.order.iter().filter_map(|id| r.origin(id)).collect();
    assert_eq!(points.len(), 4, "the profile reused the points clicked: {:?}", d.nodes);
    for (p, want) in points.iter().zip(CORNERS) {
        assert!((0..3).all(|i| (p[i] - want[i]).abs() < 10.0), "{p:?} near {want:?}");
    }
    let profile = d.nodes.iter().find(|n| matches!(n.operation, Operation::Polyline { closed: true, .. })).expect("a closed profile");
    assert_eq!(h.state().active_family().unwrap().modeller.selection, vec![profile.id.clone()], "the profile drawn is selected");
    tool(&mut h, "Extrusion");
    let d = definition(&h);
    let r = d.evaluate(&Default::default(), &d.preview);
    let form = d.nodes.iter().find(|n| matches!(n.operation, Operation::Extrude { .. })).expect("a solid form");
    assert!(matches!(r.values.get(&form.id), Some(Evaluated::Form { mesh, .. }) if mesh.closed), "{:?}", r.diagnostics);
    // Back to Modify, the points selected in the order 2, 1, 3, 4 with Ctrl and made adaptive: numbered so.
    tool(&mut h, "Modify");
    click_model(&mut h, CORNERS[1], Modifiers::NONE);
    for k in [0, 2, 3] {
        click_model(&mut h, CORNERS[k], Modifiers::CTRL);
    }
    tool(&mut h, "Make Adaptive");
    let d = definition(&h);
    let numbers: Vec<u32> = d
        .nodes
        .iter()
        .filter_map(|n| match &n.operation {
            Operation::Point { host: Host::Adaptive { number, .. }, .. } => Some(*number),
            _ => None,
        })
        .collect();
    assert_eq!(numbers, [2, 1, 3, 4]);
    // Loaded into the project, the project has it, adaptive, with its form.
    press(&mut h, "Load into Project");
    let m = &h.state().session.model;
    let f = m.families.values().find(|f| f.adaptive.is_some()).expect("the project has the family");
    assert_eq!(f.adaptive.as_ref().map(|d| d.next_number()), Some(5));
}

#[test]
fn a_gizmo_arrow_dragged_moves_the_point_along_its_axis_and_undo_puts_it_back() {
    let mut h = modelling();
    tool(&mut h, "Point");
    click_model(&mut h, [500., 500., 0.], Modifiers::NONE);
    tool(&mut h, "Modify");
    let d = definition(&h);
    let id = d.nodes[0].id.clone();
    assert_eq!(h.state().active_family().unwrap().modeller.selection, vec![id.clone()], "the point made is selected");
    let at = |h: &Harness<BimApp>| {
        let d = definition(h);
        d.evaluate(&Default::default(), &d.preview).origin(&id).unwrap()
    };
    let before = at(&h);
    // The z arrow points up the screen from the point: a drag along it raises the point.
    let (base, tip) = {
        let m = &h.state().active_family().unwrap().modeller;
        let o = before;
        let scale = m.camera.unwrap().scale;
        (m.screen(o), m.screen([o[0], o[1], o[2] + 60. / scale]))
    };
    let grab = base + (tip - base) * 0.7;
    drag_screen(&mut h, grab, grab + vec2(0., -80.), PointerButton::Primary);
    let after = at(&h);
    assert!(after[2] > before[2] + 50., "raised: {before:?} -> {after:?}");
    assert!((after[0] - before[0]).abs() < 1e-6 && (after[1] - before[1]).abs() < 1e-6, "only along z");
    tool(&mut h, "Undo");
    assert_eq!(at(&h), before);
    // Delete takes it away.
    tool(&mut h, "Delete");
    assert!(definition(&h).nodes.is_empty());
}

#[test]
fn a_point_clicked_on_a_line_is_hosted_on_it() {
    let mut h = modelling();
    tool(&mut h, "Line");
    click_model(&mut h, [0., 0., 0.], Modifiers::NONE);
    click_model(&mut h, [2000., 0., 0.], Modifiers::NONE);
    h.key_press(Key::Enter);
    h.run();
    let d = definition(&h);
    assert!(d.nodes.iter().any(|n| matches!(n.operation, Operation::Line { .. })), "{:?}", d.nodes);
    tool(&mut h, "Point");
    click_model(&mut h, [1000., 0., 0.], Modifiers::NONE);
    let d = definition(&h);
    assert!(d.nodes.iter().any(|n| matches!(&n.operation, Operation::Point { host: Host::Curve { .. }, .. })), "{:?}", d.nodes);
    assert!(matches!(h.state().active_family().unwrap().modeller.tool, Draw::Point));
}

/// The four-point panel in the project, the Component tool placing it.
fn placing_the_panel() -> Harness<'static, BimApp> {
    let mut h = app("");
    h.state_mut()
        .session
        .execute("family", &json!({"name":"Adaptive panel","types":{"A":{}},"adaptive":bimcraft_core::adaptive::four_point_panel()}))
        .unwrap();
    h.state_mut().component = Some(("Adaptive panel".into(), "A".into()));
    h.state_mut().set_tool(Tool::Component);
    h.run();
    h
}

fn instances(h: &Harness<BimApp>) -> Vec<Vec<(u32, [f64; 3])>> {
    let m = &h.state().session.model;
    m.elements
        .values()
        .filter_map(|e| {
            if let Element::Component(c) = e { Some(m.adaptive_points(c).into_iter().map(|(n, f)| (n, f.origin)).collect()) } else { None }
        })
        .collect()
}

#[test]
fn an_adaptive_component_is_placed_by_clicking_its_points_in_order_in_a_plan() {
    let mut h = placing_the_panel();
    let corners = [P2(0., 0.), P2(3000., 500.), P2(3200., 2500.), P2(-200., 2000.)];
    for (k, p) in corners.iter().enumerate() {
        assert!(instances(&h).is_empty(), "nothing placed before the last point");
        click(&mut h, *p);
        if k < 3 {
            assert_eq!(h.state().adaptive_clicks.len(), k + 1);
        }
    }
    let placed = instances(&h);
    assert_eq!(placed.len(), 1, "the fourth click places it");
    for ((n, at), want) in placed[0].iter().zip(corners) {
        assert!((at[0] - want.0).abs() < 1.0 && (at[1] - want.1).abs() < 1.0 && at[2].abs() < 1e-6, "point {n}: {at:?} at {want:?}");
    }
    assert!(h.state().adaptive_clicks.is_empty());
    // A second, its first point clicked on the first's third: it lands exactly there.
    click(&mut h, P2(3205., 2496.));
    assert_eq!(h.state().adaptive_clicks[0], placed[0][2].1);
    // Escape forgets the points clicked and keeps the tool.
    h.key_press(Key::Escape);
    h.run();
    assert!(h.state().adaptive_clicks.is_empty());
    assert!(matches!(h.state().tool, Tool::Component));
}

#[test]
fn an_adaptive_instance_selected_shows_grips_and_a_drag_moves_its_point() {
    let mut h = placing_the_panel();
    for p in [P2(0., 0.), P2(3000., 0.), P2(3000., 2000.), P2(0., 2000.)] {
        click(&mut h, p);
    }
    h.key_press(Key::Escape);
    h.run();
    let id = find(&h, |e| matches!(e, Element::Component(_)));
    h.state_mut().selection = vec![id];
    h.state_mut().set_tool(Tool::Modify);
    h.run();
    drag(&mut h, P2(3000., 2000.), P2(4000., 3000.));
    let points = &instances(&h)[0];
    let third = points.iter().find(|(n, _)| *n == 3).unwrap().1;
    assert!((third[0] - 4000.).abs() < 1.0 && (third[1] - 3000.).abs() < 1.0, "{third:?}");
    let first = points.iter().find(|(n, _)| *n == 1).unwrap().1;
    assert!(first[0].abs() < 1.0 && first[1].abs() < 1.0, "the others stay: {first:?}");
    // One undo step puts it back.
    h.state_mut().run("undo", json!({}));
    let third = instances(&h)[0].iter().find(|(n, _)| *n == 3).unwrap().1;
    assert!((third[0] - 3000.).abs() < 1.0, "{third:?}");
}

#[test]
fn a_point_selected_shows_revits_adaptive_fields_and_make_adaptive_toggles_it() {
    let mut h = modelling();
    four_points_and_a_profile(&mut h);
    tool(&mut h, "Modify");
    for (k, mods) in [(0, Modifiers::NONE), (1, Modifiers::CTRL), (2, Modifiers::CTRL), (3, Modifiers::CTRL)] {
        click_model(&mut h, CORNERS[k], mods);
    }
    tool(&mut h, "Make Adaptive");
    // Point 1 alone: Properties shows what Revit's palette does, with Revit's defaults but one: a new placement point
    // orients to its host (Revit's, to the instance), square to the surface it is put on.
    click_model(&mut h, CORNERS[0], Modifiers::NONE);
    assert!(h.query_by_label("Adaptive Component").is_some());
    for (field, value) in [
        ("Point", "Placement Point (Adaptive)"),
        ("Orients to", "Host (xyz)"),
        ("Show Placement Number", "Always"),
        ("Show Reference Planes", "Always"),
    ] {
        assert_eq!(combo_value(&h, field), value, "Properties shows {field}");
    }
    // Make Adaptive again on an adaptive point: it is a reference point again, and the others close up.
    tool(&mut h, "Make Adaptive");
    let d = definition(&h);
    let first = &d.nodes[0].id;
    assert_eq!(d.number(first), None);
    assert_eq!(d.next_number(), 4, "three placement points are left, numbered 1 to 3");
    assert_eq!(combo_value(&h, "Point"), "Reference Point");
    // And again: adaptive, numbered next.
    tool(&mut h, "Make Adaptive");
    assert_eq!(definition(&h).number(first), Some(4));
}

#[test]
fn an_adaptive_family_is_a_document_with_its_own_ribbon_properties_and_browser_as_in_revit() {
    let mut h = modelling();
    // Its own ribbon, in place of the project's.
    for label in ["Create", "Point Element", "Family Types", "Load into Project", "Load into Project and Close", "Close Family"] {
        assert!(h.query_by_label(label).is_some(), "the family document has {label}");
    }
    assert!(h.query_by_label("Architecture").is_none(), "the project's ribbon is away");
    // The Project Browser lists the family's views.
    assert!(h.query_all_by_label("Ref. Level").count() >= 2, "a floor plan and a ceiling plan");
    assert!(h.query_by_label("{3D}").is_some());
    // A tool in hand, then a point selected: the contextual tab names it, as Revit's.
    tool(&mut h, "Point");
    assert!(h.query_all_by_label("Modify | Place Reference Point").count() >= 1, "the tab, and the Options Bar says it too");
    click_model(&mut h, [500., 500., 0.], Modifiers::NONE);
    tool(&mut h, "Modify");
    assert!(h.query_all_by_label("Modify | Reference Points").count() >= 1);
    assert!(h.query_by_label("Make Adaptive").is_some());
    // Family Types opens its dialog of parameters and types; OK closes it.
    tool(&mut h, "Family Types");
    assert!(matches!(h.state().active_family().and_then(|e| e.dialog), Some(crate::editor::DocDialog::Types)));
    press(&mut h, "OK");
    assert!(h.state().active_family().is_some_and(|e| e.dialog.is_none()));
    // Load into Project and Close: the project has the family, and its document is gone.
    press(&mut h, "Load into Project and Close");
    assert!(h.state().active_family().is_none());
    assert!(h.state().session.model.families.values().any(|f| f.adaptive.is_some()));
    assert!(h.query_by_label("Architecture").is_some(), "the project's ribbon is back");
}

#[test]
fn edit_family_on_a_deformed_instance_shows_the_family_straight_until_it_is_replayed() {
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    h.state_mut()
        .session
        .execute("family", &json!({"name":"Adaptive panel","types":{"A":{}},"adaptive":bimcraft_core::adaptive::four_point_panel()}))
        .unwrap();
    // Point 3 raised 260 mm in this instance: the instance leans.
    let raised = json!({"family":"Adaptive panel","at":[0,0],"adaptive":{"frames":{"3":{"origin":[1200,900,500]}}}});
    let id = serde_json::from_value(h.state_mut().session.execute("component", &raised).unwrap()["id"].clone()).unwrap();
    h.state_mut().selection = vec![id];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    let z_of_p3 = |h: &Harness<BimApp>| {
        let ed = h.state().active_family().unwrap();
        let d = ed.adaptive.as_ref().unwrap();
        match d.evaluate(&ed.values(), &d.preview).values.get("p3") {
            Some(Evaluated::Point { frame }) => frame.z,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(z_of_p3(&h), [0., 0., 1.], "as Revit's: the family as defined, its points on its axes");
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.selection = vec!["p3".into()];
    }
    h.run();
    assert!(h.query_by_label("Rotation X").is_some(), "Properties says how the point is turned");
    // Replayed (on the Create tab), it is the instance as it is: point 3 raised, its axes leaning with the instance's.
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    let z = z_of_p3(&h);
    assert!(z[2] < 0.999 && z[2] > 0.9, "{z:?}");
}

/// A family of a placement point that takes the project's axes, Global (xyz), and a triangle on it (the point, 1 m along its X
/// and 1 m along its Y) extruded 500 up: a form that stands as the project's axes do.
fn on_the_projects_axes() -> Definition {
    use bimcraft_core::adaptive::{Appearance, Frame, Node, OrientsTo, Transform};
    use bimcraft_core::family::Expr;
    let node = |id: &str, operation: Operation| Node { id: id.into(), name: id.into(), operation, appearance: Appearance::default() };
    let on_p1 = |offset: [f64; 3]| Operation::Point {
        host: Host::Frame { point: "p1".into() },
        transform: Transform { offset: offset.map(Expr::Number), ..Transform::default() },
    };
    let p1 = Host::Adaptive { number: 1, frame: Frame::at([0.; 3]), orients: OrientsTo::Global };
    let nodes = vec![
        node("p1", Operation::Point { host: p1, transform: Transform::default() }),
        node("q", on_p1([1000., 0., 0.])),
        node("r", on_p1([0., 1000., 0.])),
        node("loop", Operation::Polyline { points: vec!["p1".into(), "q".into(), "r".into()], closed: true }),
        node("form", Operation::Extrude { chain: "loop".into(), distance: Expr::Number(500.), direction: Some([0., 0., 1.]) }),
    ];
    Definition { nodes, ..Definition::default() }
}

#[test]
fn replay_instance_evaluates_the_family_on_the_instances_axes_as_the_project_does() {
    // A copy of a family whose point takes the project's axes, turned a quarter in the project. It holds its placement in its
    // own axes, so the document, replaying it, takes the project's axes as the copy has them there: the project's east is the
    // copy's -Y. Point for point, the document evaluates what the project does, and Properties says point 1 is turned a
    // quarter back; before the replay, on the family's own axes, it is not turned at all.
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    let family = json!({"name": "Global", "types": {"A": {}}, "adaptive": on_the_projects_axes()});
    h.state_mut().session.execute("family", &family).unwrap();
    let turned = json!({"family": "Global", "placements": [{"adaptive": {"frames": {"1": {"origin": [2000, 3000, 0]}}}, "angle": 90}]});
    let id = serde_json::from_value(h.state_mut().session.execute("adaptive_place", &turned).unwrap()["ids"][0].clone()).unwrap();
    h.state_mut().selection = vec![id];
    h.state_mut().edit_family("Global");
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.selection = vec!["p1".into()];
    }
    h.run();
    assert!(h.query_by_label("Rotation Z").is_some(), "Properties says how the point is turned");
    assert_eq!(h.query_all_by_label("-90.00°").count(), 0, "on the family's own axes, unturned");
    assert_eq!(h.state().active_family().map(|ed| ed.project()), Some(bimcraft_core::adaptive::Frame::default()));
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.selection = vec!["p1".into()];
    }
    h.run();
    let ed = h.state().active_family().unwrap();
    assert_eq!(ed.replaying(), Some(id));
    let d = ed.adaptive.as_ref().unwrap();
    let document = d.evaluate_in(&ed.values(), &d.preview, ed.project());
    let m = &h.state().session.model;
    let Some(Element::Component(c)) = m.elements.get(id) else { panic!("the copy") };
    assert_eq!(ed.project(), m.component_project(c).unwrap());
    let project = m.component_adaptive_evaluation(c).unwrap();
    let point_frame = |r: &bimcraft_core::adaptive::Evaluation, point: &str| match r.values.get(point) {
        Some(Evaluated::Point { frame }) => *frame,
        other => panic!("{point}: {other:?}"),
    };
    for point in ["p1", "q", "r"] {
        let (a, b) = (point_frame(&document, point), point_frame(&project, point));
        for (u, v) in [(a.origin, b.origin), (a.x, b.x), (a.y, b.y), (a.z, b.z)] {
            assert!((0..3).all(|k| (u[k] - v[k]).abs() < 1e-9), "{point}: the document has {a:?}, the project {b:?}");
        }
    }
    // In the copy's own axes, 1 m along the project's east is 1 m along its -Y.
    let (p1, q) = (point_frame(&document, "p1"), point_frame(&document, "q"));
    let along = [q.origin[0] - p1.origin[0], q.origin[1] - p1.origin[1], q.origin[2] - p1.origin[2]];
    assert!(along[0].abs() < 1e-9 && (along[1] + 1000.).abs() < 1e-9 && along[2].abs() < 1e-9, "{along:?}");
    assert!(h.query_all_by_label("-90.00°").count() > 0, "Properties: point 1 turned a quarter back, as the copy has the project's axes");
}

#[test]
fn replay_instance_of_a_copy_on_its_familys_test_placement_shows_it_where_the_project_does() {
    // A copy placed without frames of its own stands on its family's test placement, here with point 3 raised 500 over the
    // frame the family defines it on. Replayed, the document takes that test placement, the project's (with a frame for each
    // point), not the family's frames nor its own test placement as edited and not loaded (point 3 at 1000): point for point it
    // evaluates what the project does, point 3 at 740, not at 240 nor at 1000.
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    let mut panel = serde_json::to_value(bimcraft_core::adaptive::four_point_panel()).unwrap();
    panel["preview"] = json!({"frames": {"3": {"origin": [1200, 900, 740]}}});
    h.state_mut().session.execute("family", &json!({"name": "Adaptive panel", "types": {"A": {}}, "adaptive": panel})).unwrap();
    let placed = h.state_mut().session.execute("component", &json!({"family": "Adaptive panel", "at": [0, 0]})).unwrap();
    let id = serde_json::from_value(placed["id"].clone()).unwrap();
    h.state_mut().selection = vec![id];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    if let Some(d) = h.state_mut().active_family_mut().and_then(|ed| ed.adaptive.as_mut()) {
        d.preview.frames.insert(3, bimcraft_core::adaptive::Frame::at([1200., 900., 1000.]));
    }
    press(&mut h, "Replay Instance");
    let ed = h.state().active_family().unwrap();
    assert_eq!(ed.replaying(), Some(id));
    let d = ed.adaptive.as_ref().unwrap();
    let document = d.evaluate_in(&ed.values(), &d.preview, ed.project());
    let m = &h.state().session.model;
    let Some(Element::Component(c)) = m.elements.get(id) else { panic!("the copy") };
    assert!(c.adaptive.is_none(), "the copy stands on the family's test placement");
    let project = m.component_adaptive_evaluation(c).unwrap();
    assert_eq!(project.origin("p3"), Some([1200., 900., 740.]), "the project draws point 3 where the test placement has it");
    for point in ["p1", "p2", "p3", "p4"] {
        let (a, b) = (document.origin(point).unwrap(), project.origin(point).unwrap());
        assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-9), "{point}: the document has {a:?}, the project {b:?}");
    }
}

/// The copy `component` places with `params`.
fn placed(h: &mut Harness<BimApp>, params: serde_json::Value) -> bimcraft_core::model::Id {
    let r = h.state_mut().session.execute("component", &params).unwrap();
    serde_json::from_value(r["id"].clone()).unwrap()
}

/// Where the project evaluates point `point` of adaptive copy `id`.
fn point_of(h: &Harness<BimApp>, id: bimcraft_core::model::Id, point: &str) -> Option<[f64; 3]> {
    let m = &h.state().session.model;
    let Some(Element::Component(c)) = m.elements.get(id) else { return None };
    m.component_adaptive_evaluation(c).ok().and_then(|r| r.origin(point))
}

/// A window with the four-point panel, its test placement's point 3 at 740.
fn panel_on_a_test_placement() -> Harness<'static, BimApp> {
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    let mut panel = serde_json::to_value(bimcraft_core::adaptive::four_point_panel()).unwrap();
    panel["preview"] = json!({"frames": {"3": {"origin": [1200, 900, 740]}}});
    h.state_mut().session.execute("family", &json!({"name": "Adaptive panel", "types": {"A": {}}, "adaptive": panel})).unwrap();
    h
}

#[test]
fn apply_to_instance_after_an_edited_replay_loads_the_edit_with_the_familys_own_test_placement() {
    // Two copies placed without frames of their own stand on the family's test placement, point 3 at 740. The first is
    // replayed, its point 3 raised to 900 and the panel made 90 thick, and applied: the family loads 90 thick with the test
    // placement it had, so the second copy stays where it stood, and the first alone takes the placement, as frames of its own.
    let mut h = panel_on_a_test_placement();
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0]}));
    let second = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0]}));
    let test_placement = h.state().session.model.families["Adaptive panel"].adaptive.as_ref().map(|a| a.preview.clone());
    let second_at = point_of(&h, second, "p3");
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    if let Some(d) = h.state_mut().active_family_mut().and_then(|ed| ed.adaptive.as_mut()) {
        d.preview.frames.insert(3, bimcraft_core::adaptive::Frame::at([1200., 900., 900.]));
        for n in &mut d.nodes {
            if let Operation::Extrude { distance, .. } = &mut n.operation {
                *distance = bimcraft_core::family::Expr::Number(90.);
            }
        }
    }
    h.run();
    press(&mut h, "Apply to Instance");
    press(&mut h, "Overwrite the existing version");
    let m = &h.state().session.model;
    let family = m.families["Adaptive panel"].adaptive.as_ref().unwrap();
    let thick = |n: &bimcraft_core::adaptive::Node| matches!(&n.operation, Operation::Extrude { distance: bimcraft_core::family::Expr::Number(t), .. } if *t == 90.);
    assert!(family.nodes.iter().any(thick), "the edit is loaded");
    assert_eq!(Some(&family.preview), test_placement.as_ref(), "the family keeps its test placement");
    assert!(second_at.is_some_and(|p| p[2] == 740.), "{second_at:?}");
    assert_eq!(point_of(&h, second, "p3"), second_at, "the other copy stays on the family's test placement");
    assert_eq!(point_of(&h, first, "p3"), Some([1200., 900., 900.]), "the copy replayed takes the placement");
}

#[test]
fn apply_to_instance_of_a_replay_left_as_it_was_loads_nothing_and_moves_no_other_copy() {
    // The first copy has frames of its own, point 3 at 1000; the second stands on the family's test placement, point 3 at
    // 740. The first replayed and applied as it was changes nothing of the family: nothing is asked, and the second copy
    // stays where it stood, not on the first's frames.
    let mut h = panel_on_a_test_placement();
    let own = json!({"frames": {"3": {"origin": [1200, 900, 1000]}}});
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0], "adaptive": own}));
    let second = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0]}));
    let family = h.state().session.model.families["Adaptive panel"].clone();
    let second_at = point_of(&h, second, "p3");
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    press(&mut h, "Apply to Instance");
    assert!(h.query_by_label("Overwrite the existing version").is_none(), "nothing to load, nothing asked");
    assert_eq!(h.state().session.model.families["Adaptive panel"], family, "the family is as it was");
    assert_eq!(point_of(&h, second, "p3"), second_at, "the other copy stays on the family's test placement");
    assert_eq!(point_of(&h, first, "p3"), Some([1200., 900., 1000.]), "the copy replayed keeps its frames");
}

#[test]
fn apply_to_instance_once_the_instance_replayed_is_deleted_keeps_the_familys_test_placement() {
    // The first copy, with frames of its own (point 3 at 1000), is replayed and then deleted in the project: Apply to Instance
    // has no instance to give the placement to, and the family keeps its test placement. Nothing is asked, and the second
    // copy, placed without frames of its own, stays where it stood (point 3 at 740), not on the first's frames.
    let mut h = panel_on_a_test_placement();
    let own = json!({"frames": {"3": {"origin": [1200, 900, 1000]}}});
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0], "adaptive": own}));
    let second = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0]}));
    let family = h.state().session.model.families["Adaptive panel"].clone();
    let second_at = point_of(&h, second, "p3");
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    h.state_mut().selection.clear();
    h.state_mut().session.execute("delete", &json!({"ids": [first]})).unwrap();
    h.run();
    press(&mut h, "Apply to Instance");
    assert!(h.query_by_label("Overwrite the existing version").is_none(), "nothing to load, nothing asked");
    assert_eq!(h.state().session.model.families["Adaptive panel"], family, "the family keeps its test placement");
    assert_eq!(point_of(&h, second, "p3"), second_at, "the other copy stays where it stood");
    let kept = family.adaptive.as_ref().map(|a| &a.preview);
    assert_eq!(h.state().active_family().and_then(|ed| ed.adaptive.as_ref()).map(|d| &d.preview), kept, "and the document shows it");
    // Undone back to the replay, it is still of the instance that is gone: Apply to Instance gives nothing to anything.
    h.state_mut().family_undo();
    h.run();
    h.run();
    if h.query_by_label("Apply to Instance").is_some() {
        press(&mut h, "Apply to Instance");
    }
    assert!(h.query_by_label("Overwrite the existing version").is_none());
    assert_eq!(point_of(&h, second, "p3"), second_at, "the other copy still stands where it stood");
    assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_none() && ed.problem.is_none()));
}

#[test]
fn undo_past_replay_instance_ends_the_replay_so_apply_never_gives_the_instance_the_familys_placement() {
    // The copy, placed with frames of its own (point 3 at 1000), replayed and the replay undone: the document shows the
    // family's test placement again and no longer replays, so there is no Apply to Instance to give the copy that placement.
    let mut h = panel_on_a_test_placement();
    let own = json!({"frames": {"3": {"origin": [1200, 900, 1000]}}});
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0], "adaptive": own}));
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    assert!(h.query_by_label("Apply to Instance").is_some());
    h.state_mut().family_undo();
    h.run();
    h.run();
    assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_none()), "undone, it no longer replays");
    assert!(h.query_by_label("Apply to Instance").is_none());
    assert_eq!(shown_at(&h, "p3")[2], 740., "the family's test placement");
    assert_eq!(point_of(&h, first, "p3"), Some([1200., 900., 1000.]), "and the copy keeps its own");
}

#[test]
fn replay_instance_after_points_are_renumbered_in_the_document_shows_each_point_where_the_project_has_it() {
    // Point 3 numbered 4 in the document before the copy, placed with frames of its own (point 3 at 1000), is replayed: its
    // frame of point 3 goes to the point the document numbers 4, so point 3 is shown at 1000 as in the project.
    let mut h = panel_on_a_test_placement();
    let own = json!({"frames": {"3": {"origin": [1200, 900, 1000]}}});
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0], "adaptive": own}));
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    if let Some(d) = h.state_mut().active_family_mut().and_then(|ed| ed.adaptive.as_mut()) {
        d.set_number("p3", 4).unwrap();
    }
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    for p in ["p1", "p2", "p3", "p4"] {
        assert_eq!(Some(shown_at(&h, p)), point_of(&h, first, p), "{p}");
    }
}

#[test]
fn apply_to_instance_after_points_are_renumbered_in_a_replay_keeps_the_test_placement_on_its_points() {
    // Point 3 numbered 4 while the first copy replays, as Properties' Number does: the two points swap numbers, and the test
    // placement's frame goes with point 3. Applied, the family loads its points renumbered with its own test placement
    // numbered the same way, so the second copy, placed without frames of its own, keeps its shape: point 3 stays at 740 and
    // point 4 where the family has it. The third, placed with frames of its own, keeps them by number, as Revit's reload
    // does: a renumbering is a change of the family's, and its frame 3 now places point 4.
    let mut h = panel_on_a_test_placement();
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0]}));
    let second = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0]}));
    let own = json!({"frames": {"3": {"origin": [1200, 900, 1000]}}});
    let third = placed(&mut h, json!({"family": "Adaptive panel", "at": [9000, 0], "adaptive": own}));
    let points = |h: &Harness<BimApp>, id: bimcraft_core::model::Id| ["p1", "p2", "p3", "p4"].map(|p| point_of(h, id, p));
    let (first_at, second_at) = (points(&h, first), points(&h, second));
    let own_frames = |h: &Harness<BimApp>| match h.state().session.model.elements.get(third) {
        Some(Element::Component(c)) => c.adaptive.clone(),
        _ => None,
    };
    let third_frames = own_frames(&h);
    assert!(second_at[2].is_some_and(|p| p[2] == 740.), "{second_at:?}");
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    if let Some(d) = h.state_mut().active_family_mut().and_then(|ed| ed.adaptive.as_mut()) {
        d.set_number("p3", 4).unwrap();
    }
    h.run();
    press(&mut h, "Apply to Instance");
    press(&mut h, "Overwrite the existing version");
    let family = h.state().session.model.families["Adaptive panel"].adaptive.clone().unwrap();
    assert_eq!((family.number("p3"), family.number("p4")), (Some(4), Some(3)), "the numbers are loaded");
    assert_eq!(points(&h, second), second_at, "the other copy keeps its shape");
    assert_eq!(own_frames(&h), third_frames, "the one with frames of its own keeps them, by number");
    assert_eq!(point_of(&h, third, "p4"), Some([1200., 900., 1000.]), "so its frame 3 places point 4 now");
    assert_eq!(points(&h, first), first_at, "and so does the copy replayed");
}

/// A drag in the modelling view from model point `from`, `by` points across the screen, with the Modify tool.
fn drag_model(h: &mut Harness<BimApp>, from: [f64; 3], by: egui::Vec2) {
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.tool = Draw::Modify;
    }
    h.run();
    let a = h.state().active_family().unwrap().modeller.screen(from);
    h.hover_at(a);
    h.run();
    h.event(Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run();
    for t in [0.25, 0.5, 0.75, 1.0] {
        h.hover_at(a + by * t);
        h.run();
    }
    h.event(Event::PointerButton { pos: a + by, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run();
}

/// Where the family document shows point `point`, as it evaluates its test placement.
fn shown_at(h: &Harness<BimApp>, point: &str) -> [f64; 3] {
    let ed = h.state().active_family().unwrap();
    let d = ed.adaptive.as_ref().unwrap();
    d.evaluate_in(&ed.values(), &d.preview, ed.project()).origin(point).unwrap()
}

#[test]
fn a_point_dragged_while_an_instance_replays_moves_that_instance_alone() {
    // The first copy, placed without frames of its own, replays on the family's test placement, which has a frame for point 3
    // only. Point 1 dragged in the modelling view moves the replay's frame of it, not the family's own, so Apply to Instance
    // loads nothing, the first copy takes point 1 where it was dragged and the second copy keeps it where the family has it.
    let mut h = panel_on_a_test_placement();
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0]}));
    let second = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0]}));
    let family = h.state().session.model.families["Adaptive panel"].clone();
    let (first_at, second_at) = (point_of(&h, first, "p1"), point_of(&h, second, "p1"));
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    let from = shown_at(&h, "p1");
    drag_model(&mut h, from, vec2(80., 0.));
    let to = shown_at(&h, "p1");
    assert!((0..3).any(|k| (to[k] - from[k]).abs() > 1.), "the drag moves point 1: {from:?} to {to:?}");
    press(&mut h, "Create");
    press(&mut h, "Apply to Instance");
    assert!(h.query_by_label("Overwrite the existing version").is_none(), "nothing of the family changed, nothing asked");
    assert_eq!(h.state().session.model.families["Adaptive panel"], family, "the family is as it was");
    assert_eq!(point_of(&h, second, "p1"), second_at, "the other copy keeps point 1 where the family has it");
    assert_eq!(point_of(&h, first, "p1"), Some(to), "the copy replayed takes it where it was dragged");
    assert_ne!(point_of(&h, first, "p1"), first_at);
}

/// The four-point panel with a shape handle `h` beside it, loaded as "Adaptive panel".
fn panel_with_a_handle() -> Harness<'static, BimApp> {
    use bimcraft_core::adaptive::{Frame, Node};
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    let mut panel = bimcraft_core::adaptive::four_point_panel();
    panel.nodes.push(Node {
        id: "h".into(),
        name: "Shape handle point".into(),
        operation: Operation::Point {
            host: Host::Handle { frame: Frame::at([600., -500., 0.]), orients: Default::default(), constrained: Default::default() },
            transform: Default::default(),
        },
        appearance: Default::default(),
    });
    h.state_mut().session.execute("family", &json!({"name": "Adaptive panel", "types": {"A": {}}, "adaptive": panel})).unwrap();
    h
}

#[test]
fn a_shape_handle_moved_with_move_while_an_instance_replays_moves_that_instance_alone() {
    // As a drag does: Move takes the handle held in the replay, so Apply to Instance loads nothing and the other copy keeps it.
    let mut h = panel_with_a_handle();
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0]}));
    let second = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0]}));
    let family = h.state().session.model.families["Adaptive panel"].clone();
    let second_at = point_of(&h, second, "h");
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    let from = shown_at(&h, "h");
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.selection = vec!["h".into()];
        ed.modeller.tool = Draw::Move { from: Some(from), copy: false };
    }
    h.run();
    click_model(&mut h, [from[0] + 300., from[1], from[2]], Modifiers::NONE);
    let to = shown_at(&h, "h");
    assert!((0..3).any(|k| (to[k] - from[k]).abs() > 1.), "Move moves the handle: {from:?} to {to:?}");
    press(&mut h, "Create");
    press(&mut h, "Apply to Instance");
    assert!(h.query_by_label("Overwrite the existing version").is_none(), "nothing of the family changed, nothing asked");
    assert_eq!(h.state().session.model.families["Adaptive panel"], family, "the family is as it was");
    assert_eq!(point_of(&h, second, "h"), second_at, "the other copy keeps the handle where the family has it");
    assert_eq!(point_of(&h, first, "h"), Some(to), "the copy replayed takes it where it was moved");
}

#[test]
fn a_shape_handle_dragged_while_an_instance_replays_moves_that_instance_alone() {
    // A shape handle beside the panel, where the family has it until an instance drags it. Dragged while the first copy
    // replays, it is held in the replay where it stood and moved there, not in the family, so Apply to Instance loads nothing,
    // the first copy takes the handle where it was dragged and the second keeps it where the family has it.
    let mut h = panel_with_a_handle();
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0]}));
    let second = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0]}));
    let family = h.state().session.model.families["Adaptive panel"].clone();
    let (first_at, second_at) = (point_of(&h, first, "h"), point_of(&h, second, "h"));
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    let from = shown_at(&h, "h");
    drag_model(&mut h, from, vec2(80., 0.));
    let to = shown_at(&h, "h");
    assert!((0..3).any(|k| (to[k] - from[k]).abs() > 1.), "the drag moves the handle: {from:?} to {to:?}");
    press(&mut h, "Create");
    press(&mut h, "Apply to Instance");
    assert!(h.query_by_label("Overwrite the existing version").is_none(), "nothing of the family changed, nothing asked");
    assert_eq!(h.state().session.model.families["Adaptive panel"], family, "the family is as it was");
    assert_eq!(point_of(&h, second, "h"), second_at, "the other copy keeps the handle where the family has it");
    assert_eq!(point_of(&h, first, "h"), Some(to), "the copy replayed takes it where it was dragged");
    assert_ne!(point_of(&h, first, "h"), first_at);
}

#[test]
fn a_point_drawn_on_the_placement_plane_chosen_lies_on_it_as_in_revit() {
    let mut h = modelling();
    tool(&mut h, "Point");
    // Ref. Level to begin with, as Revit's template; Center (Front/Back) chosen in the Options Bar.
    assert_eq!(combo_value(&h, "Placement Plane"), "Level : Ref. Level");
    choose(&mut h, "Placement Plane", "Reference Plane : Center (Front/Back)");
    click_model(&mut h, [800., 0., 600.], Modifiers::NONE);
    let d = definition(&h);
    let id = d.nodes.last().map(|n| n.id.clone()).expect("a point made");
    let at = d.evaluate(&Default::default(), &d.preview).origin(&id).expect("it evaluates");
    assert!(at[1].abs() < 1e-6 && (at[0] - 800.).abs() < 20. && (at[2] - 600.).abs() < 20., "on the plane y = 0: {at:?}");
    assert_eq!(
        d.work_plane(&id),
        Some(bimcraft_core::adaptive::WorkPlane::Plane(bimcraft_core::family::PlaneRef::Plane(bimcraft_core::family::CENTER_FRONT_BACK)))
    );
    // Properties says so, as Revit's Work Plane.
    tool(&mut h, "Modify");
    assert!(h.query_by_label("Work Plane").is_some());
    assert!(h.query_all_by_label("Reference Plane : Center (Front/Back)").count() >= 1);
}

#[test]
fn placement_plane_lists_the_familys_own_named_planes_and_a_point_drawn_on_one_lies_on_it() {
    let mut h = modelling();
    // A reference plane of the family's own, 400 mm in front of Center (Front/Back).
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.planes.push(
            serde_json::from_value(serde_json::json!({"guid": "1b2c3d4e-5f60-4a71-8b92-a3b4c5d6e7f8", "name": "Face",
                "start": [-1000, -400, 0], "end": [1000, -400, 0], "up": [0, 0, 1]}))
            .expect("a plane"),
        );
    }
    h.run();
    tool(&mut h, "Point");
    choose(&mut h, "Placement Plane", "Reference Plane : Face");
    click_model(&mut h, [800., -400., 600.], Modifiers::NONE);
    let d = definition(&h);
    let id = d.nodes.last().map(|n| n.id.clone()).expect("a point made");
    let at = d.evaluate(&Default::default(), &d.preview).origin(&id).expect("it evaluates");
    assert!((at[1] + 400.).abs() < 1e-6 && (at[0] - 800.).abs() < 20. && (at[2] - 600.).abs() < 20., "on the plane y = -400: {at:?}");
    let face = bimcraft_core::family::PlaneRef::Plane(bimcraft_core::ids::Guid::parse("1b2c3d4e-5f60-4a71-8b92-a3b4c5d6e7f8").unwrap());
    assert_eq!(d.work_plane(&id), Some(bimcraft_core::adaptive::WorkPlane::Plane(face)));
    tool(&mut h, "Modify");
    assert!(h.query_all_by_label("Reference Plane : Face").count() >= 1, "Properties names it as its Work Plane");
}

#[test]
fn pick_in_placement_plane_takes_the_plane_clicked_in_the_view_as_in_revit() {
    let mut h = modelling();
    tool(&mut h, "Point");
    // Pick, first in the list: the next click picks a plane rather than placing a point.
    choose(&mut h, "Placement Plane", "Pick…");
    assert!(h.state().active_family().unwrap().modeller.picking_plane);
    click_model(&mut h, [800., 0., 600.], Modifiers::NONE);
    let ed = h.state().active_family().unwrap();
    assert!(!ed.modeller.picking_plane, "picked");
    assert_eq!(
        ed.modeller.work_plane,
        bimcraft_core::adaptive::WorkPlane::Plane(bimcraft_core::family::PlaneRef::Plane(bimcraft_core::family::CENTER_FRONT_BACK))
    );
    assert!(definition(&h).nodes.is_empty(), "a pick places nothing");
    assert_eq!(combo_value(&h, "Placement Plane"), "Reference Plane : Center (Front/Back)");
}

#[test]
fn a_point_clicked_near_another_snaps_onto_it_as_in_revit() {
    let mut h = modelling();
    tool(&mut h, "Point");
    click_model(&mut h, [500., 500., 0.], Modifiers::NONE);
    let parent = definition(&h).nodes[0].id.clone();
    // Drawn on the parent's own XY plane, clicked a few pixels off it: on it exactly, no offset.
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.work_plane =
            bimcraft_core::adaptive::WorkPlane::Point { point: parent.clone(), plane: bimcraft_core::adaptive::Plane::Xy };
    }
    h.run();
    let near = h.state().active_family().unwrap().modeller.screen([500., 500., 0.]) + vec2(4.0, -3.0);
    click_at(&mut h, near);
    let d = definition(&h);
    let child = d.nodes.last().map(|n| n.id.clone()).unwrap();
    assert_ne!(child, parent, "a new point");
    let r = d.evaluate(&Default::default(), &d.preview);
    assert_eq!(r.origin(&child), r.origin(&parent), "snapped onto its parent");
    assert!(
        matches!(&d.nodes.last().unwrap().operation, Operation::Point { host: Host::Plane { point, .. }, transform } if *point == parent
            && transform.offset.iter().all(|o| *o == bimcraft_core::family::Expr::Number(0.))),
        "hosted on its plane at no offset: {:?}",
        d.nodes.last()
    );
}

/// The modeller with a point at the origin and one 2000 mm east of it, Modify in hand and nothing selected.
pub(super) fn two_points() -> Harness<'static, BimApp> {
    let mut h = modelling();
    tool(&mut h, "Point");
    click_model(&mut h, [0., 0., 0.], Modifiers::NONE);
    click_model(&mut h, [2000., 0., 0.], Modifiers::NONE);
    tool(&mut h, "Modify");
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.selection.clear();
    }
    h.run();
    h
}

#[test]
fn a_box_dragged_selects_what_is_inside_it_or_what_it_touches_as_in_revit() {
    let mut h = modelling();
    tool(&mut h, "Point");
    click_model(&mut h, [0., 0., 0.], Modifiers::NONE);
    click_model(&mut h, [2000., 0., 0.], Modifiers::NONE);
    tool(&mut h, "Modify");
    let d = definition(&h);
    let (a, b) = (d.nodes[0].id.clone(), d.nodes[1].id.clone());
    let screen = |h: &Harness<BimApp>, p: [f64; 3]| h.state().active_family().unwrap().modeller.screen(p);
    let (pa, pb) = (screen(&h, [0., 0., 0.]), screen(&h, [2000., 0., 0.]));
    let (lo, hi) = (pa.min(pb) - vec2(30., 30.), pa.max(pb) + vec2(30., 30.));
    // Left to right round both: both.
    drag_screen(&mut h, lo, hi, PointerButton::Primary);
    let mut selected = h.state().active_family().unwrap().modeller.selection.clone();
    selected.sort();
    let mut both = vec![a.clone(), b.clone()];
    both.sort();
    assert_eq!(selected, both, "a window takes what is inside it");
    // Right to left round the second only: the second.
    drag_screen(&mut h, pb + vec2(20., 20.), pb - vec2(20., 20.), PointerButton::Primary);
    assert_eq!(h.state().active_family().unwrap().modeller.selection, vec![b.clone()], "a crossing takes what it touches");
    // A drag on empty space selects nothing and leaves the view where it was: it no longer orbits.
    let camera = h.state().active_family().unwrap().modeller.camera.map(|c| (c.azimuth, c.elevation));
    drag_screen(&mut h, pa + vec2(300., 200.), pa + vec2(360., 240.), PointerButton::Primary);
    assert!(h.state().active_family().unwrap().modeller.selection.is_empty());
    assert_eq!(h.state().active_family().unwrap().modeller.camera.map(|c| (c.azimuth, c.elevation)), camera);
}

#[test]
fn the_viewcube_looks_from_the_face_clicked_and_its_house_goes_home_as_in_revit() {
    let mut h = modelling();
    let (cam, rect) = {
        let m = &h.state().active_family().unwrap().modeller;
        (m.camera.expect("a camera"), m.rect)
    };
    let faces = crate::orbit::Orbit::cube_faces(&cam, rect);
    let front = faces.iter().find(|(_, label, ..)| *label == "FRONT").expect("the front face shows");
    let centre = front.0.iter().fold(Pos2::ZERO, |a, q| a + q.to_vec2() / 4.0);
    click_at(&mut h, centre);
    let now = h.state().active_family().unwrap().modeller.camera.unwrap();
    assert_eq!((now.azimuth, now.elevation), (-90., 0.), "seen from the front");
    click_at(&mut h, crate::orbit::Orbit::home_rect(rect).center());
    let home = h.state().active_family().unwrap().modeller.camera.unwrap();
    assert_eq!((home.azimuth, home.elevation), (bimcraft_core::view3d::AZIMUTH, bimcraft_core::view3d::ELEVATION), "home again");
    assert!(definition(&h).nodes.is_empty(), "the cube's clicks select and place nothing");
}

#[test]
fn move_copy_and_rotate_take_the_selection_from_two_clicks_as_in_revit() {
    let mut h = modelling();
    tool(&mut h, "Line");
    click_model(&mut h, [0., 0., 0.], Modifiers::NONE);
    click_model(&mut h, [1000., 0., 0.], Modifiers::NONE);
    h.key_press(Key::Enter);
    h.run();
    tool(&mut h, "Modify");
    let d = definition(&h);
    let line = d.nodes.iter().find(|n| matches!(n.operation, Operation::Line { .. })).map(|n| n.id.clone()).expect("a line");
    let (a, b) = match &d.nodes.iter().find(|n| n.id == line).unwrap().operation {
        Operation::Line { a, b } => (a.clone(), b.clone()),
        other => panic!("{other:?}"),
    };
    let at = |h: &Harness<BimApp>, id: &str| {
        let d = definition(h);
        d.evaluate(&Default::default(), &d.preview).origin(id).unwrap()
    };
    let close = |p: [f64; 3], q: [f64; 3]| (0..3).all(|i| (p[i] - q[i]).abs() < 20.);
    // Move: the line selected, from its first point (snapped) to 500 mm north of it.
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.selection = vec![line.clone()];
    }
    h.run();
    tool(&mut h, "Move");
    click_model(&mut h, [0., 0., 0.], Modifiers::NONE);
    click_model(&mut h, [0., 500., 0.], Modifiers::NONE);
    assert!(close(at(&h, &a), [0., 500., 0.]) && close(at(&h, &b), [1000., 500., 0.]), "moved: {:?} {:?}", at(&h, &a), at(&h, &b));
    assert_eq!(h.state().active_family().unwrap().modeller.tool, Draw::Modify, "back to Modify after one move");
    // Copy: the line again, 500 mm further; the original stays, the copy is selected.
    let count = definition(&h).nodes.len();
    tool(&mut h, "Copy");
    click_model(&mut h, [0., 500., 0.], Modifiers::NONE);
    click_model(&mut h, [0., 1000., 0.], Modifiers::NONE);
    assert_eq!(definition(&h).nodes.len(), count + 3, "a line and its two points copied");
    assert!(close(at(&h, &a), [0., 500., 0.]), "the original stays");
    // Rotate the original a quarter turn about its middle: its ends swap round it.
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.selection = vec![line.clone()];
    }
    h.run();
    tool(&mut h, "Rotate");
    click_model(&mut h, [1000., 500., 0.], Modifiers::NONE);
    click_model(&mut h, [500., 1000., 0.], Modifiers::NONE);
    assert!(close(at(&h, &b), [500., 1000., 0.]) && close(at(&h, &a), [500., 0., 0.]), "turned: {:?} {:?}", at(&h, &a), at(&h, &b));
}

/// The value of `name` in the type the family document previews.
fn parameter(h: &Harness<BimApp>, name: &str) -> Option<f64> {
    match h.state().active_family()?.values().get(name)? {
        bimcraft_core::family::Val::Number(x) => Some(*x),
        bimcraft_core::family::Val::Currency(amount) => Some(amount.number()),
        bimcraft_core::family::Val::Text(_) | bimcraft_core::family::Val::Choice { .. } | bimcraft_core::family::Val::Empty => None,
    }
}

/// How high the only point of the family stands, as the type it previews has it.
fn height(h: &Harness<BimApp>) -> f64 {
    let ed = h.state().active_family().unwrap();
    let d = definition(h);
    let r = d.evaluate(&ed.values(), &d.preview);
    r.origin(&d.nodes[0].id).map(|p| p[2]).unwrap()
}

/// The "=" of the row of Properties named `row`, scrolled to first, as a user scrolls the palette to it.
fn equals(h: &mut Harness<BimApp>, row: &str) {
    let label = format!("Associate Family Parameter: {row}");
    h.get_by_label(&label).scroll_to_me();
    h.run();
    press(h, &label);
}

#[test]
fn the_equals_button_ties_each_offset_and_rotation_of_a_point_to_a_family_parameter_as_in_revit() {
    let mut h = modelling();
    tool(&mut h, "Point");
    click_model(&mut h, [500., 500., 0.], Modifiers::NONE);
    tool(&mut h, "Modify");
    click_model(&mut h, [500., 500., 0.], Modifiers::NONE);
    // One row for each offset and rotation, no Offset or Rotation Angle beside them.
    assert!(h.query_by_label("Associate Family Parameter: Offset").is_none());
    assert!(h.query_by_label("Associate Family Parameter: Rotation Angle").is_none());
    // OffsetZ, typed: the point rises off its work plane.
    type_role(&mut h, Role::TextInput, "OffsetZ (mm)", "250");
    assert!((height(&h) - 250.).abs() < 1e-6, "typed, the offset lifts the point: {}", height(&h));
    // "=" opens Associate Family Parameter; New Parameter makes a length named Height, a type's, of the value the field had.
    equals(&mut h, "OffsetZ (mm)");
    assert!(h.query_by_label("Associate Family Parameter").is_some());
    press(&mut h, "New Parameter");
    type_into(&mut h, "Name:", "Panel Offset");
    press(&mut h, "OK");
    assert_eq!(parameter(&h, "Panel Offset"), Some(250.), "the new parameter takes the value the field had");
    press(&mut h, "OK");
    assert!(h.query_by_label("Associate Family Parameter").is_none(), "OK closes it");
    let tied = |h: &Harness<BimApp>| match &definition(h).nodes[0].operation {
        Operation::Point { transform, .. } => transform.offset[2].clone(),
        _ => panic!("a point"),
    };
    assert_eq!(tied(&h), bimcraft_core::family::Expr::Formula("Panel Offset".into()));
    // The type's value changed in Family Types moves the point.
    tool(&mut h, "Family Types");
    type_into(&mut h, "Parameter Value Panel Offset", "800");
    press(&mut h, "OK");
    assert!((height(&h) - 800.).abs() < 1e-6, "the parameter drives the offset: {}", height(&h));
    // A rotation takes angles only: Panel Offset is not offered.
    equals(&mut h, "RotZ (degrees)");
    assert!(h.query_by_label("Panel Offset").is_none(), "a length is not offered for an angle");
    press(&mut h, "Cancel");
    // <None> unties it, keeping the value it had.
    equals(&mut h, "OffsetZ (mm)");
    press(&mut h, "<None>");
    press(&mut h, "OK");
    assert_eq!(tied(&h), bimcraft_core::family::Expr::Number(800.));
}

#[test]
fn a_value_typed_with_several_points_selected_goes_to_every_one_as_in_revit() {
    let mut h = modelling();
    tool(&mut h, "Point");
    for p in [[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.], [0., 800., 0.]] {
        click_model(&mut h, p, Modifiers::NONE);
    }
    tool(&mut h, "Modify");
    // Selected last to first, so the order selected is not the order drawn.
    let ids: Vec<String> = definition(&h).nodes.iter().rev().map(|n| n.id.clone()).collect();
    assert_eq!(ids.len(), 4);
    let places = |h: &Harness<BimApp>| -> Vec<[f64; 2]> {
        let d = definition(h);
        ids.iter()
            .filter_map(|id| match &d.nodes.iter().find(|n| &n.id == id)?.operation {
                Operation::Point { host: Host::World { frame, .. } | Host::Adaptive { frame, .. }, .. } => {
                    Some([frame.origin[0], frame.origin[1]])
                }
                _ => None,
            })
            .collect()
    };
    let before = places(&h);
    assert_eq!(before.len(), 4);
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.modeller.selection = ids.clone();
    }
    h.run();
    let offsets = |h: &Harness<BimApp>| -> Vec<bimcraft_core::family::Expr> {
        definition(h)
            .nodes
            .iter()
            .map(|n| match &n.operation {
                Operation::Point { transform, .. } => transform.offset[2].clone(),
                _ => panic!("a point"),
            })
            .collect()
    };
    // One palette, the first's rows: OffsetZ typed there lifts all four.
    type_role(&mut h, Role::TextInput, "OffsetZ (mm)", "250");
    assert_eq!(offsets(&h), vec![bimcraft_core::family::Expr::Number(250.); 4]);
    // "=" ties all four to the parameter made.
    equals(&mut h, "OffsetZ (mm)");
    press(&mut h, "New Parameter");
    type_into(&mut h, "Name:", "Panel Offset");
    press(&mut h, "OK");
    press(&mut h, "OK");
    assert_eq!(offsets(&h), vec![bimcraft_core::family::Expr::Formula("Panel Offset".into()); 4]);
    // Point made Placement Point: all four, numbered in the order selected.
    choose(&mut h, "Point", "Placement Point (Adaptive)");
    let d = definition(&h);
    assert_eq!(ids.iter().map(|id| d.number(id)).collect::<Vec<_>>(), [Some(1), Some(2), Some(3), Some(4)]);
    // Each keeps its own place.
    assert_eq!(places(&h), before, "each stands where it stood");
}

/// Three points on the work plane, the first selected with the others (`Shared`), as the palette has them.
fn three_points() -> (Definition, Vec<String>) {
    let mut d = Definition::default();
    let ids = vec![d.add_point([0., 0., 0.]), d.add_point([1000., 0., 0.]), d.add_point([0., 800., 0.])];
    (d, ids)
}

fn offset_z(d: &Definition, id: &str) -> bimcraft_core::family::Expr {
    match &d.nodes.iter().find(|n| n.id == id).expect("the point").operation {
        Operation::Point { transform, .. } => transform.offset[2].clone(),
        _ => panic!("a point"),
    }
}

fn set_offset_z(d: &mut Definition, id: &str, e: bimcraft_core::family::Expr) {
    if let Some(Operation::Point { transform, .. }) = d.nodes.iter_mut().find(|n| n.id == id).map(|n| &mut n.operation) {
        transform.offset[2] = e;
    }
}

#[test]
fn a_row_typed_with_several_selected_leaves_a_row_another_ties_to_a_parameter_tied() {
    use bimcraft_core::family::Expr;
    let (mut d, ids) = three_points();
    set_offset_z(&mut d, &ids[2], Expr::Formula("Height".into()));
    let shared = crate::adaptive_editor::Shared::of(&d, &ids).expect("several selected");
    // OffsetZ typed in the first's row.
    set_offset_z(&mut d, &ids[0], Expr::Number(100.));
    assert_eq!(shared.apply(&mut d), None);
    assert_eq!(offset_z(&d, &ids[1]), Expr::Number(100.), "the second takes it");
    assert_eq!(offset_z(&d, &ids[2]), Expr::Formula("Height".into()), "the third stays tied, as in Revit");
}

#[test]
fn a_rows_host_changed_in_the_relationship_with_several_selected_is_the_first_ones_alone() {
    let (mut d, ids) = three_points();
    let kept: Vec<_> = d.nodes.iter().map(|n| n.operation.clone()).collect();
    let shared = crate::adaptive_editor::Shared::of(&d, &ids).expect("several selected");
    // The first hosted on the second's frame, as the relationship's raw editor does it: the others keep their own hosts.
    if let Some(n) = d.nodes.iter_mut().find(|n| n.id == ids[0]) {
        n.operation = Operation::Point { host: Host::Frame { point: ids[1].clone() }, transform: Default::default() };
    }
    assert_eq!(shared.apply(&mut d), None);
    assert_eq!(d.nodes[1].operation, kept[1]);
    assert_eq!(d.nodes[2].operation, kept[2]);
}

#[test]
fn orients_to_with_a_placement_point_and_a_shape_handle_selected_goes_to_both() {
    use bimcraft_core::adaptive::{OrientsTo, PointType};
    let (mut d, ids) = three_points();
    d.set_point_type(&ids[0], PointType::Placement).expect("on the work plane");
    d.set_point_type(&ids[1], PointType::ShapeHandle).expect("on the work plane");
    let orients = |d: &Definition, id: &str| match &d.nodes.iter().find(|n| n.id == id).expect("the point").operation {
        Operation::Point { host: Host::Adaptive { orients, .. } | Host::Handle { orients, .. }, .. } => *orients,
        _ => panic!("adaptive"),
    };
    let shared = crate::adaptive_editor::Shared::of(&d, &ids[..2]).expect("several selected");
    if let Some(Operation::Point { host: Host::Adaptive { orients, .. }, .. }) =
        d.nodes.iter_mut().find(|n| n.id == ids[0]).map(|n| &mut n.operation)
    {
        *orients = OrientsTo::Global;
    }
    assert_eq!(shared.apply(&mut d), None);
    assert_eq!(orients(&d, &ids[1]), OrientsTo::Global);
}

#[test]
fn point_made_adaptive_with_several_selected_goes_to_every_one_that_can_be() {
    use bimcraft_core::adaptive::PointType;
    let (mut d, ids) = three_points();
    // The second is hosted on the first, so it cannot be made adaptive; the third after it still is.
    if let Some(n) = d.nodes.iter_mut().find(|n| n.id == ids[1]) {
        n.operation = Operation::Point { host: Host::Frame { point: ids[0].clone() }, transform: Default::default() };
    }
    let shared = crate::adaptive_editor::Shared::of(&d, &ids).expect("several selected");
    d.set_point_type(&ids[0], PointType::Placement).expect("on the work plane");
    assert!(shared.apply(&mut d).is_some(), "the one refused is told");
    assert_eq!(d.point_type(&ids[2]), Some(PointType::Placement));
    assert_eq!(d.point_type(&ids[1]), Some(PointType::Reference));
}

/// A point that can't be made adaptive with the others selected is told over the view, though the others were changed, until
/// the draft changes again.
#[test]
fn the_point_refused_among_several_made_adaptive_is_told_until_the_next_change() {
    let mut h = modelling();
    let (d, ids) = three_points();
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.adaptive = Some(d);
        if let Some(n) = ed.adaptive.as_mut().and_then(|d| d.nodes.iter_mut().find(|n| n.id == ids[1])) {
            n.operation = Operation::Point { host: Host::Frame { point: ids[0].clone() }, transform: Default::default() };
        }
        ed.modeller.selection = ids.clone();
    }
    h.run();
    let said = |h: &Harness<BimApp>| h.state().active_family().and_then(|ed| ed.problem().map(str::to_string));
    assert_eq!(said(&h), None);
    choose(&mut h, "Point", "Placement Point (Adaptive)");
    for _ in 0..3 {
        h.run();
    }
    assert_eq!(definition(&h).number(&ids[2]), Some(2), "the others are adaptive");
    assert!(said(&h).is_some_and(|p| p.contains("is hosted")), "the one refused is told: {:?}", said(&h));
    if let Some(ed) = h.state_mut().active_family_mut() {
        set_offset_z(ed.adaptive.as_mut().expect("adaptive"), &ids[0], bimcraft_core::family::Expr::Number(100.));
    }
    h.run();
    assert_eq!(said(&h), None, "gone with the next change");
}

#[test]
fn pick_takes_a_points_plane_even_with_a_reference_plane_in_front_of_it_as_in_revit() {
    let mut h = modelling();
    tool(&mut h, "Point");
    click_model(&mut h, [500., 500., 0.], Modifiers::NONE);
    let point = definition(&h).nodes[0].id.clone();
    // Center (Front/Back) lies between the eye and the point: the point's own planes, drawn around it, are what is picked there.
    for off in [vec2(5., 3.), vec2(-6., 2.), vec2(3., -6.)] {
        choose(&mut h, "Placement Plane", "Pick…");
        let at = h.state().active_family().unwrap().modeller.screen([500., 500., 0.]) + off;
        click_at(&mut h, at);
        let ed = h.state().active_family().unwrap();
        assert!(!ed.modeller.picking_plane, "picked");
        assert!(
            matches!(&ed.modeller.work_plane, bimcraft_core::adaptive::WorkPlane::Point { point: p, .. } if *p == point),
            "one of the point's planes, {off:?}: {:?}",
            ed.modeller.work_plane
        );
    }
    // Away from any point, a reference plane is still picked.
    choose(&mut h, "Placement Plane", "Pick…");
    click_model(&mut h, [800., 0., 600.], Modifiers::NONE);
    let ed = h.state().active_family().unwrap();
    assert_eq!(
        ed.modeller.work_plane,
        bimcraft_core::adaptive::WorkPlane::Plane(bimcraft_core::family::PlaneRef::Plane(bimcraft_core::family::CENTER_FRONT_BACK))
    );
}

#[test]
fn family_ortho_shift_constrains_move_on_horizontal_and_vertical_3d_work_planes() {
    use bimcraft_core::family::{CENTER_FRONT_BACK, PlaneRef, REF_LEVEL};
    for (plane, target) in [(REF_LEVEL, [650.0, 200.0, 0.0]), (CENTER_FRONT_BACK, [650.0, 0.0, 200.0])] {
        let mut h = modelling();
        tool(&mut h, "Line");
        click_model(&mut h, [0.0, 0.0, 0.0], Modifiers::NONE);
        click_model(&mut h, [1000.0, 0.0, 0.0], Modifiers::NONE);
        h.key_press(Key::Enter);
        h.run();
        tool(&mut h, "Modify");
        let d = definition(&h);
        let node = d.nodes.iter().find(|n| matches!(n.operation, Operation::Line { .. })).unwrap();
        let a = match &node.operation {
            Operation::Line { a, .. } => a.clone(),
            other => panic!("{other:?}"),
        };
        let ed = h.state_mut().active_family_mut().unwrap();
        ed.modeller.selection = vec![node.id.clone()];
        ed.modeller.work_plane = bimcraft_core::adaptive::WorkPlane::Plane(PlaneRef::Plane(plane));
        h.run();
        tool(&mut h, "Move");
        click_model(&mut h, [0.0, 0.0, 0.0], Modifiers::NONE);
        h.event(Event::ModifiersChanged(Modifiers::SHIFT));
        h.run();
        click_model(&mut h, target, Modifiers::SHIFT);
        let d = definition(&h);
        let moved = d.evaluate(&Default::default(), &d.preview).origin(&a).unwrap();
        assert!((0..3).all(|i| (moved[i] - [650.0, 0.0, 0.0][i]).abs() < 20.0), "{plane:?}: constrained move: {moved:?}");
    }
}

#[test]
fn family_ortho_shift_draws_past_an_existing_off_axis_point_without_moving_it() {
    let mut h = modelling();
    tool(&mut h, "Point");
    click_model(&mut h, [0.0, 0.0, 0.0], Modifiers::NONE);
    click_model(&mut h, [650.0, 200.0, 0.0], Modifiers::NONE);
    let before = definition(&h);
    let off_axis = before.nodes.last().unwrap().id.clone();
    tool(&mut h, "Line");
    click_model(&mut h, [0.0, 0.0, 0.0], Modifiers::NONE);
    h.event(Event::ModifiersChanged(Modifiers::SHIFT));
    h.run();
    click_model(&mut h, [650.0, 200.0, 0.0], Modifiers::SHIFT);
    h.key_press(Key::Enter);
    h.run();
    let d = definition(&h);
    let line = d.nodes.iter().find(|n| matches!(n.operation, Operation::Line { .. })).unwrap();
    let (a, b) = match &line.operation {
        Operation::Line { a, b } => (a, b),
        other => panic!("{other:?}"),
    };
    let r = d.evaluate(&Default::default(), &d.preview);
    let p = r.origin(b).unwrap();
    assert!((p[1] - r.origin(a).unwrap()[1]).abs() < 1e-6, "Shift must keep the new line horizontal: {p:?}");
    assert_ne!(b, &off_axis, "an off-axis point must not replace the constrained endpoint");
    let original = r.origin(&off_axis).unwrap();
    assert!((original[1] - 200.0).abs() < 20.0, "the existing point stays where it was: {original:?}");
}

#[test]
fn family_ortho_shift_line_from_a_raised_point_snaps_to_an_axis_point_on_the_plane() {
    let mut h = modelling();
    let d = h.state_mut().active_family_mut().unwrap().adaptive.as_mut().unwrap();
    let raised = d.add_point([0.0, 0.0, 500.0]);
    let target = d.add_point([650.0, 0.0, 0.0]);
    h.run();
    tool(&mut h, "Line");
    click_model(&mut h, [0.0, 0.0, 500.0], Modifiers::NONE);
    h.event(Event::ModifiersChanged(Modifiers::SHIFT));
    click_model(&mut h, [650.0, 0.0, 0.0], Modifiers::SHIFT);
    h.key_press(Key::Enter);
    h.run();
    let d = definition(&h);
    let line = d.nodes.iter().find(|n| matches!(n.operation, Operation::Line { .. })).unwrap();
    assert!(
        matches!(&line.operation, Operation::Line { a, b } if a == &raised && b == &target),
        "the on-plane axis point must be reused: {:?}",
        line.operation
    );
}

#[test]
fn family_ortho_point_drag_uses_rotated_plane_axes_and_reads_shift_each_frame() {
    use bimcraft_core::adaptive::{Frame, Plane, Transform, WorkPlane};
    let mut h = modelling();
    let d = h.state_mut().active_family_mut().unwrap().adaptive.as_mut().unwrap();
    let anchor = d.add_point([-2000.0, -2000.0, 0.0]);
    let q = std::f64::consts::FRAC_1_SQRT_2;
    d.nodes.last_mut().unwrap().operation = Operation::Point {
        host: Host::World {
            frame: Frame { origin: [-2000.0, -2000.0, 0.0], x: [q, q, 0.0], y: [-q, q, 0.0], z: [0.0, 0.0, 1.0] },
            plane: None,
        },
        transform: Transform::default(),
    };
    let point = d.add_point([0.0, 0.0, 300.0]);
    h.state_mut().active_family_mut().unwrap().modeller.work_plane = WorkPlane::Point { point: anchor, plane: Plane::Xy };
    h.state_mut().active_family_mut().unwrap().modeller.selection = vec![point.clone()];
    h.run();
    tool(&mut h, "Modify");
    let ed = h.state().active_family().unwrap();
    let start = ed.modeller.screen([0.0, 0.0, 300.0]);
    let before = ed.modeller.camera.unwrap();
    h.hover_at(start);
    h.run();
    h.event(Event::PointerButton { pos: start, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run();
    for (local, shift, expected) in [
        ([400.0, 100.0], false, [400.0, 100.0]),
        ([600.0, 150.0], true, [600.0, 0.0]),
        ([100.0, 700.0], true, [0.0, 700.0]),
        ([200.0, 650.0], false, [200.0, 650.0]),
    ] {
        let world = [(local[0] - local[1]) * q, (local[0] + local[1]) * q, 300.0];
        let pos = h.state().active_family().unwrap().modeller.screen(world);
        h.event(Event::ModifiersChanged(if shift { Modifiers::SHIFT } else { Modifiers::NONE }));
        h.hover_at(pos);
        h.run();
        let d = definition(&h);
        let p = d.evaluate(&Default::default(), &d.preview).origin(&point).unwrap();
        let local = [(p[0] + p[1]) * q, (-p[0] + p[1]) * q];
        assert!(
            (local[0] - expected[0]).abs() < 2.0 && (local[1] - expected[1]).abs() < 2.0 && (p[2] - 300.0).abs() < 1e-6,
            "drag: {local:?}, expected {expected:?}, world {p:?}"
        );
    }
    let pos = h.state().active_family().unwrap().modeller.screen([0.0, 0.0, 300.0]);
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run();
    let after = h.state().active_family().unwrap().modeller.camera.unwrap();
    assert_eq!(
        (before.azimuth, before.elevation, before.target, before.scale),
        (after.azimuth, after.elevation, after.target, after.scale)
    );
}

#[test]
fn family_ortho_shift_drag_moves_a_point_without_orbiting() {
    let mut h = modelling();
    tool(&mut h, "Point");
    click_model(&mut h, [0.0, 0.0, 0.0], Modifiers::NONE);
    let point = definition(&h).nodes.last().unwrap().id.clone();
    let d = definition(&h);
    let initial = d.evaluate(&Default::default(), &d.preview).origin(&point).unwrap();
    tool(&mut h, "Modify");
    let ed = h.state().active_family().unwrap();
    let camera = ed.modeller.camera.unwrap();
    let a = ed.modeller.screen([0.0, 0.0, 0.0]);
    let b = ed.modeller.screen([650.0, 200.0, 0.0]);
    h.event(Event::ModifiersChanged(Modifiers::SHIFT));
    h.hover_at(a);
    h.run();
    h.event(Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::SHIFT });
    h.run();
    for t in [0.25, 0.5, 0.75, 1.0] {
        h.hover_at(a + (b - a) * t);
        h.run();
    }
    h.event(Event::PointerButton { pos: b, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::SHIFT });
    h.run();
    let d = definition(&h);
    let p = d.evaluate(&Default::default(), &d.preview).origin(&point).unwrap();
    assert!((p[0] - 650.0).abs() < 20.0 && (p[1] - initial[1]).abs() < 1e-6, "Shift primary drag should move horizontally: {p:?}");
    let after = h.state().active_family().unwrap().modeller.camera.unwrap();
    assert_eq!(
        (camera.azimuth, camera.elevation, camera.target, camera.scale),
        (after.azimuth, after.elevation, after.target, after.scale)
    );
}

#[test]
fn family_ortho_shift_drag_on_empty_space_keeps_existing_navigation() {
    let mut h = modelling();
    tool(&mut h, "Modify");
    let m = &h.state().active_family().unwrap().modeller;
    let before = m.camera.map(|c| (c.azimuth, c.elevation));
    let start = m.rect.center() + vec2(200.0, 100.0);
    let end = start + vec2(80.0, 40.0);
    h.event(Event::ModifiersChanged(Modifiers::SHIFT));
    h.hover_at(start);
    h.run();
    h.event(Event::PointerButton { pos: start, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::SHIFT });
    h.run();
    for t in [0.25, 0.5, 0.75, 1.0] {
        h.hover_at(start + (end - start) * t);
        h.run();
    }
    h.event(Event::PointerButton { pos: end, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::SHIFT });
    h.run();
    let after = h.state().active_family().unwrap().modeller.camera.map(|c| (c.azimuth, c.elevation));
    assert_ne!(after, before, "Shift-drag away from a point keeps the existing orbit gesture");
    assert!(definition(&h).nodes.is_empty());
}

/// Inside the solid at the corner where the profile and its second point meet, within eight pixels of both.
const OVERLAP: [f64; 3] = [1985., 15., 0.];

fn hover_model(h: &mut Harness<BimApp>, point: [f64; 3]) {
    let pos = h.state().active_family().unwrap().modeller.screen(point);
    h.hover_at(pos);
    h.run();
}

fn tab_at(h: &mut Harness<BimApp>, point: [f64; 3]) {
    hover_model(h, point);
    key(h, Key::Tab);
}

fn profile(h: &Harness<BimApp>) -> String {
    definition(h).nodes.into_iter().find(|node| matches!(node.operation, Operation::Polyline { closed: true, .. })).unwrap().id
}

fn selected<'a>(h: &'a Harness<'_, BimApp>) -> &'a [String] {
    &h.state().active_family().unwrap().modeller.selection
}

/// An orthographic view with one screen point per millimetre for testing small changes of hit distance.
fn pick_points<const N: usize>(points: [[f64; 3]; N]) -> (Harness<'static, BimApp>, [String; N]) {
    let mut h = modelling();
    let ed = h.state_mut().active_family_mut().unwrap();
    let cam = ed.modeller.camera.as_mut().unwrap();
    (cam.azimuth, cam.elevation, cam.scale, cam.target) = (-90.0, 89.0, 1.0, [0.0; 3]);
    let d = ed.adaptive.as_mut().unwrap();
    let ids = points.map(|p| d.add_point(p));
    h.run();
    (h, ids)
}

fn point_lit(h: &Harness<BimApp>, world: [f64; 3]) -> bool {
    let at = h.state().active_family().unwrap().modeller.screen(world);
    let ink = crate::style::canvas_pal().hover;
    h.output().shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.center.distance(at) < 0.1 && c.fill == ink))
}

#[test]
fn adaptive_review_preserves_the_explicitly_cycled_point_when_distances_reorder() {
    let (mut h, [a, b, c]) = pick_points([[0.0; 3], [10.0, 0.0, 0.0], [5.0, 7.0, 0.0]]);
    let left = [4.0, 0.0, 0.0];
    let right = [6.0, 0.0, 0.0];
    hover_model(&mut h, left);
    assert_eq!(h.state().active_family().unwrap().modeller.under, [a.clone(), b.clone(), c.clone()]);
    // One complete cycle explicitly picks A again. At the other pixel B is now nearest, but A is still a candidate.
    for _ in 0..3 {
        key(&mut h, Key::Tab);
    }
    hover_model(&mut h, right);
    assert!(point_lit(&h, [0.0; 3]), "the cycled point remains in the hover colour before clicking");
    assert!(!point_lit(&h, [10.0, 0.0, 0.0]), "the newly nearest point stays in its ordinary colour");
    click_model(&mut h, right, Modifiers::NONE);
    assert_eq!(selected(&h), [a], "reordering the same three candidates keeps the explicitly cycled point");
    hover_model(&mut h, [40.0, 0.0, 0.0]);
    hover_model(&mut h, left);
    click_model(&mut h, right, Modifiers::NONE);
    assert_eq!(selected(&h), [b], "without Tab a moving pointer still takes the nearest point");
}

#[test]
fn adaptive_review_plane_pick_owns_hover_and_tab_over_an_element() {
    let (mut h, _) = pick_points([[0.0; 3], [2.0, 0.0, 0.0]]);
    let at = [1.0, 0.0, 0.0];
    tab_at(&mut h, at);
    assert_eq!(h.state().active_family().unwrap().modeller.under.len(), 2);
    h.state_mut().active_family_mut().unwrap().modeller.picking_plane = true;
    tab_at(&mut h, at);
    assert!(h.state().active_family().unwrap().modeller.under.is_empty(), "plane picking owns this pointer and Tab");
    click_model(&mut h, at, Modifiers::NONE);
    assert!(!h.state().active_family().unwrap().modeller.picking_plane);
    assert!(selected(&h).is_empty());
}

#[test]
fn adaptive_review_viewcube_owns_hover_and_tab_over_an_element() {
    let (mut h, _) = pick_points([]);
    let m = &h.state().active_family().unwrap().modeller;
    let at = crate::orbit::Orbit::cube_rect(m.rect).center();
    let pixel = at - m.rect.min;
    let cam = m.camera.unwrap();
    let world = cam.unproject((f64::from(pixel.x), f64::from(pixel.y)));
    let ed = h.state_mut().active_family_mut().unwrap();
    let d = ed.adaptive.as_mut().unwrap();
    d.add_point(world);
    d.add_point([world[0] + 2.0, world[1], world[2]]);
    h.hover_at(at);
    h.run();
    key(&mut h, Key::Tab);
    assert!(h.state().active_family().unwrap().modeller.under.is_empty(), "the cube covers both model points");
    assert!(selected(&h).is_empty());
}

#[test]
fn adaptive_review_viewcube_covers_the_placement_plane_highlight() {
    let (mut h, _) = pick_points([]);
    let ed = h.state_mut().active_family_mut().unwrap();
    let m = &mut ed.modeller;
    m.picking_plane = true;
    let cube = crate::orbit::Orbit::cube_rect(m.rect).center();
    let canvas = m.rect.center();
    let cam = m.camera.unwrap();
    let d = ed.adaptive.as_mut().unwrap();
    for pos in [canvas, cube] {
        let pixel = pos - m.rect.min;
        let id = d.add_point(cam.unproject((f64::from(pixel.x), f64::from(pixel.y))));
        d.make_adaptive(&id).unwrap();
    }
    let plane_is_lit = |h: &Harness<BimApp>| {
        let tint = crate::style::canvas_pal().hover.gamma_multiply(0.25);
        h.output()
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Path(p) if p.points.len() == 4 && p.fill == tint && p.stroke.width == 2.5))
    };
    h.hover_at(canvas);
    h.run();
    assert!(plane_is_lit(&h), "Pick lights the adaptive point's plane on the canvas");
    h.hover_at(cube);
    h.run();
    assert!(!plane_is_lit(&h), "the cube owns the pointer above the other point's plane");
}

fn shift_snap_at_the_cycled_point(tool: Draw) {
    let pointer = [100.0, 2.0, 0.0];
    let target = [98.0, 0.0, 0.0];
    let (mut h, [anchor, _, snap]) = pick_points([[0.0; 3], pointer, target]);
    let ed = h.state_mut().active_family_mut().unwrap();
    ed.modeller.tool = tool;
    if let Draw::Line(chain) = &mut ed.modeller.tool {
        chain.push(anchor);
    } else {
        ed.modeller.selection = vec![anchor];
    }
    h.event(Event::ModifiersChanged(Modifiers::SHIFT));
    hover_model(&mut h, pointer);
    // Keep Shift down over all frames, including the repaint that follows the Tab key.
    for pressed in [true, false] {
        h.event(Event::Key { key: Key::Tab, physical_key: None, pressed, repeat: false, modifiers: Modifiers::SHIFT });
    }
    h.run();
    let lit = point_lit(&h, target);
    click_model(&mut h, pointer, Modifiers::SHIFT);
    let ed = h.state().active_family().unwrap();
    if let Draw::Line(chain) = &ed.modeller.tool {
        assert_eq!(chain.last(), Some(&snap), "the click reused the on-axis point");
    } else {
        let d = definition(&h);
        let moved = d.evaluate(&Default::default(), &d.preview).origin(&ed.modeller.selection[0]);
        assert_eq!(moved, Some(target), "the click takes the on-axis position");
    }
    assert!(lit, "the on-axis point the click takes must already be drawn in the hover colour");
}

#[test]
fn adaptive_review_shift_line_lights_the_cycled_snap_the_click_reuses() {
    shift_snap_at_the_cycled_point(Draw::Line(Vec::new()));
}

#[test]
fn adaptive_review_shift_move_lights_the_cycled_snap_the_click_takes() {
    shift_snap_at_the_cycled_point(Draw::Move { from: Some([0.0; 3]), copy: false });
}

#[test]
fn adaptive_review_shift_copy_lights_the_cycled_snap_the_click_takes() {
    shift_snap_at_the_cycled_point(Draw::Move { from: Some([0.0; 3]), copy: true });
}

/// The five-point path of the profile, closed by repeating its first vertex.
fn profile_lit(h: &Harness<BimApp>) -> bool {
    let m = &h.state().active_family().unwrap().modeller;
    let points = CORNERS.iter().chain(&CORNERS[..1]).map(|p| m.screen(*p)).collect::<Vec<_>>();
    fn lit(shape: &egui::Shape, points: &[Pos2]) -> bool {
        match shape {
            egui::Shape::Path(p) if p.points == points => {
                p.stroke.color == egui::epaint::ColorMode::Solid(crate::style::canvas_pal().hover)
            }
            egui::Shape::Vec(v) => v.iter().any(|s| lit(s, points)),
            _ => false,
        }
    }
    h.output().shapes.iter().any(|s| lit(&s.shape, &points))
}

#[test]
fn tab_steps_through_the_point_the_line_and_the_form_under_the_pointer_and_a_click_takes_the_one_lit() {
    let (mut h, points, form) = super::family_temporary_hide::adaptive();
    let profile = profile(&h);
    click_model(&mut h, OVERLAP, Modifiers::NONE);
    assert_eq!(selected(&h), &points[1..2]);
    for id in [&profile, &form, &points[1]] {
        tab_at(&mut h, OVERLAP);
        click_model(&mut h, OVERLAP, Modifiers::NONE);
        assert_eq!(selected(&h), std::slice::from_ref(id));
    }
    assert!(!profile_lit(&h));
    tab_at(&mut h, OVERLAP);
    assert!(profile_lit(&h), "the profile is drawn in the hover colour before clicking it");
    hover_model(&mut h, [-1000., -1000., 0.]);
    click_model(&mut h, OVERLAP, Modifiers::NONE);
    assert_eq!(selected(&h), &points[1..2], "returning to the corner starts with its point again");
}

#[test]
fn tab_over_the_adaptive_view_leaves_no_widget_focused() {
    let (mut h, ..) = super::family_temporary_hide::adaptive();
    tab_at(&mut h, OVERLAP);
    assert!(h.ctx.memory(|m| m.focused()).is_none(), "Tab over the modelling view");
    shift_key(&mut h, Key::Tab);
    assert!(h.ctx.memory(|m| m.focused()).is_none(), "Shift+Tab over the modelling view");
}

#[test]
fn tab_over_a_point_on_a_line_lets_point_element_host_the_new_point_on_the_line() {
    let (mut h, ..) = super::family_temporary_hide::adaptive();
    let curve_id = profile(&h);
    tool(&mut h, "Point");
    let at = [1970., 0., 0.];
    let m = &h.state().active_family().unwrap().modeller;
    assert!(m.screen(CORNERS[1]).distance(m.screen(at)) < bimcraft_core::adaptive::REACH as f32);
    tab_at(&mut h, at);
    click_model(&mut h, at, Modifiers::NONE);
    assert!(
        definition(&h)
            .nodes
            .iter()
            .any(|n| matches!(&n.operation, Operation::Point { host: Host::Curve { curve, .. }, .. } if *curve == curve_id)),
        "the new point is hosted on the line beneath the corner"
    );
}

#[test]
fn what_is_hidden_for_now_is_no_candidate_for_tab() {
    let (mut h, points, form) = super::family_temporary_hide::adaptive();
    let curve = profile(&h);
    h.state_mut().active_family_mut().unwrap().modeller.selection = vec![form];
    h.run();
    shortcut(&mut h, "HH");
    hover_model(&mut h, OVERLAP);
    assert_eq!(h.state().active_family().unwrap().modeller.under, [points[1].clone(), curve]);
    // Keep the pointer over the same candidates. Clicking opens Properties for the new selection and can resize the view.
    tab_at(&mut h, OVERLAP);
    assert!(profile_lit(&h), "the first Tab highlights the visible line");
    tab_at(&mut h, OVERLAP);
    click_model(&mut h, OVERLAP, Modifiers::NONE);
    assert_eq!(selected(&h), &points[1..2], "the hidden solid is skipped when cycling");
}

#[test]
fn tab_in_a_dialog_over_the_modelling_view_moves_focus_to_the_next_field() {
    let (mut h, ..) = super::family_temporary_hide::adaptive();
    press(&mut h, "Family Category and Parameters");
    let field = h.get_all_by_label("OmniClass Number").max_by(|a, b| a.rect().center().x.total_cmp(&b.rect().center().x)).unwrap();
    let at = field.rect().center();
    assert!(h.state().active_family().unwrap().modeller.rect.contains(at), "the dialog lies over the view");
    field.focus();
    h.hover_at(at);
    h.run();
    let before = h.ctx.memory(|m| m.focused()).expect("the dialog field has focus");
    key(&mut h, Key::Tab);
    let after = h.ctx.memory(|m| m.focused()).expect("the dialog keeps the keyboard");
    assert_ne!(before, after);
}

#[test]
fn adaptive_tab_screenshots() {
    let Ok(folder) = std::env::var("BIMCRAFT_S3_DUMP") else { return };
    std::fs::create_dir_all(&folder).unwrap();
    for profile in [crate::style::Profile::Rev, crate::style::Profile::BimCraft] {
        for (look, theme, light_canvas) in [
            ("light", egui::ThemePreference::Light, false),
            ("dark", egui::ThemePreference::Dark, false),
            ("mixed", egui::ThemePreference::Dark, true),
        ] {
            let (mut h, ..) = super::family_temporary_hide::adaptive();
            if profile == crate::style::Profile::BimCraft {
                h.state_mut().profile = profile;
                h.state_mut().docking = Default::default();
            }
            h.ctx.options_mut(|options| options.theme_preference = theme);
            h.state_mut().light_canvas = light_canvas;
            h.run();
            for what in ["profile", "form"] {
                tab_at(&mut h, OVERLAP);
                h.render().unwrap().save(std::path::Path::new(&folder).join(format!("{profile:?}-{look}-{what}.png"))).unwrap();
            }
        }
    }
}

#[test]
fn spline_through_points_draws_a_smooth_curve_through_the_points_selected_in_the_order_selected() {
    let mut h = modelling();
    tool(&mut h, "Point");
    for p in &CORNERS[..3] {
        click_model(&mut h, *p, Modifiers::NONE);
    }
    tool(&mut h, "Modify");
    // Picked the other way round: the curve runs in the order picked.
    for (k, mods) in [(2, Modifiers::NONE), (1, Modifiers::CTRL), (0, Modifiers::CTRL)] {
        click_model(&mut h, CORNERS[k], mods);
    }
    let picked = selected(&h).to_vec();
    tool(&mut h, "Spline Through Points");
    let d = definition(&h);
    let spline = d.nodes.iter().find(|n| matches!(n.operation, Operation::Spline { .. })).expect("a spline");
    assert!(matches!(&spline.operation, Operation::Spline { points, closed: false } if *points == picked), "{:?}", spline.operation);
    assert_eq!(selected(&h), std::slice::from_ref(&spline.id), "the spline made is selected");
    assert!(!d.evaluate(&Default::default(), &d.preview).failed());
}

/// A click on the control named `label` of the family's Properties, scrolled into sight first as a user would.
fn press_seen(h: &mut Harness<BimApp>, label: &str) {
    h.get_by_label(label).scroll_to_me();
    h.run();
    press(h, label);
}

#[test]
fn each_ready_made_panel_is_made_from_the_manage_tab_while_the_family_is_not_adaptive() {
    for (label, made) in [
        ("Four-Point Panel", bimcraft_core::adaptive::four_point_panel()),
        ("Six-Point Panel", bimcraft_core::adaptive::six_point_panel()),
        ("Nine-Point Panel", bimcraft_core::adaptive::nine_point_panel()),
        ("Framed Panel (Lofts)", bimcraft_core::adaptive::frame_panel_loft()),
        ("Framed Panel (Sweep)", bimcraft_core::adaptive::frame_panel_sweep()),
    ] {
        let mut h = modelling();
        if let Some(ed) = h.state_mut().active_family_mut() {
            ed.adaptive = None;
        }
        h.run();
        tool(&mut h, "Manage");
        tool(&mut h, label);
        assert_eq!(definition(&h), made, "{label}");
    }
}

#[test]
fn a_section_of_the_catalogue_is_loaded_into_the_family_and_unloaded_unless_a_sweep_carries_it() {
    let mut h = modelling();
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.adaptive = Some(bimcraft_core::adaptive::frame_panel_sweep());
    }
    h.run();
    press_seen(&mut h, "All elements and the test placement");
    press_seen(&mut h, "Loaded profiles");
    let names = |h: &Harness<BimApp>| definition(h).profiles.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    press_seen(&mut h, "Load section");
    assert_eq!(names(&h), ["Frame 60x100", "IPE 100"], "the catalogue's IPE 100, the list's first choice");
    // The section no sweep carries goes; the frame's profile, which the frame's sweep carries, stays, and the panel says why.
    h.get_all_by_label("Unload").nth(1).expect("an Unload for each profile").scroll_to_me();
    h.run();
    h.get_all_by_label("Unload").nth(1).expect("an Unload for each profile").click();
    h.run();
    assert_eq!(names(&h), ["Frame 60x100"]);
    press_seen(&mut h, "Unload");
    assert_eq!(names(&h), ["Frame 60x100"]);
    assert!(h.query_by_label_contains("carries profile `Frame 60x100`").is_some(), "the refusal is shown");
}

// ---------- the Forms panel: Extrusion, Patch, Loft, Sweep, Revolve and Swept Blend of the lines drawn ----------

/// One line drawn with Line on the Placement Plane in use, as each line is drawn on its own: its two ends clicked, then Enter.
/// Its id.
fn line_between(h: &mut Harness<BimApp>, a: [f64; 3], b: [f64; 3]) -> String {
    let lines = |h: &Harness<BimApp>| -> Vec<String> {
        definition(h).nodes.into_iter().filter(|n| matches!(n.operation, Operation::Line { .. })).map(|n| n.id).collect()
    };
    let before = lines(h);
    click_model(h, a, Modifiers::NONE);
    click_model(h, b, Modifiers::NONE);
    key(h, Key::Enter);
    lines(h).into_iter().find(|id| !before.contains(id)).expect("a line drawn")
}

/// The lines round `corners`, each drawn on its own with Line on the Placement Plane in use, one beginning on the point the one
/// before ends on: their ids, in the order drawn.
fn lines_round(h: &mut Harness<BimApp>, corners: &[[f64; 3]]) -> Vec<String> {
    (0..corners.len()).map(|k| line_between(h, corners[k], corners[(k + 1) % corners.len()])).collect()
}

/// The square of `CORNERS` on Ref. Level, four lines drawn one by one: their ids.
fn four_lines(h: &mut Harness<BimApp>) -> Vec<String> {
    tool(h, "Line");
    lines_round(h, &CORNERS)
}

/// The middle of line `id` as the family has it: where a click picks the line.
fn middle(h: &Harness<BimApp>, id: &str) -> [f64; 3] {
    let d = definition(h);
    let r = d.evaluate(&Default::default(), &d.preview);
    let Some(Evaluated::Curve { curve }) = r.values.get(id) else { panic!("`{id}` is no curve") };
    let s = curve.samples();
    let (a, b) = (s[0], s[s.len() - 1]);
    std::array::from_fn(|i| (a[i] + b[i]) / 2.)
}

/// A click at the middle of each of lines `ids`, in turn, holding `modifiers`.
fn click_lines(h: &mut Harness<BimApp>, ids: &[String], modifiers: Modifiers) {
    for id in ids {
        let at = middle(h, id);
        click_model(h, at, modifiers);
    }
}

/// Lines `ids` selected with Modify, in their order: the first clicked, the others added with Ctrl.
fn select_lines(h: &mut Harness<BimApp>, ids: &[String]) {
    tool(h, "Modify");
    click_lines(h, &ids[..1], Modifiers::NONE);
    click_lines(h, &ids[1..], Modifiers::CTRL);
    assert_eq!(selected(h), ids);
}

/// Nothing selected: Modify, and a click on the view away from everything.
fn select_nothing(h: &mut Harness<BimApp>) {
    tool(h, "Modify");
    let at = h.state().active_family().unwrap().modeller.rect.left_center() + vec2(24., 0.);
    click_at(h, at);
    assert!(selected(h).is_empty());
}

/// A reference plane of the family's own named `name`, standing on the line from `start` to `end`: one more Placement Plane,
/// "Reference Plane : `name`".
fn own_plane(h: &mut Harness<BimApp>, guid: &str, name: &str, start: [f64; 3], end: [f64; 3]) {
    if let Some(ed) = h.state_mut().active_family_mut() {
        let plane = json!({"guid": guid, "name": name, "start": start, "end": end, "up": [0, 0, 1]});
        ed.planes.push(serde_json::from_value(plane).expect("a plane"));
    }
    h.run();
}

/// Form `id` as the family evaluates it.
fn mesh(h: &Harness<BimApp>, id: &str) -> bimcraft_core::adaptive::Mesh {
    let d = definition(h);
    let r = d.evaluate(&Default::default(), &d.preview);
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => mesh.clone(),
        other => panic!("`{id}` is no form: {other:?} {:?}", r.diagnostics),
    }
}

/// The element made last.
fn last(h: &Harness<BimApp>) -> bimcraft_core::adaptive::Node {
    definition(h).nodes.last().cloned().expect("an element")
}

/// What the status bar asks for.
fn asks(h: &Harness<BimApp>) -> &'static str {
    h.state().family_prompt().unwrap_or_default()
}

#[test]
fn four_lines_drawn_one_by_one_and_selected_extrude_to_a_closed_solid_and_void_forms_makes_their_void() {
    let mut h = modelling();
    let lines = four_lines(&mut h);
    select_lines(&mut h, &lines);
    let before = definition(&h);
    tool(&mut h, "Extrusion");
    let form = last(&h);
    assert_eq!(definition(&h).nodes.len(), before.nodes.len() + 1, "one form: {:?}", h.state().status);
    assert!(matches!(&form.operation, Operation::Extrude { chain, .. } if chain.ids() == lines.as_slice()), "{:?}", form.operation);
    assert!(!form.appearance.void);
    assert!(mesh(&h, &form.id).closed, "a closed solid");
    assert_eq!(selected(&h), std::slice::from_ref(&form.id), "the form made is selected");
    assert_eq!(h.state().active_family().unwrap().modeller.tool, Draw::Modify);
    // One step of the document's history: Undo takes the form back, and the lines stay.
    tool(&mut h, "Undo");
    assert_eq!(definition(&h), before);
    // Void Forms > Void Extrusion of the same lines: a void.
    select_lines(&mut h, &lines);
    tool(&mut h, "Void Extrusion");
    let void = last(&h);
    assert!(matches!(void.operation, Operation::Extrude { .. }) && void.appearance.void, "{void:?} {:?}", h.state().status);
    assert_eq!(void.name, "Void extrusion");
}

#[test]
fn patch_with_nothing_selected_waits_for_the_curves_clicked_and_finish_spans_their_loop() {
    let mut h = modelling();
    let lines = four_lines(&mut h);
    select_nothing(&mut h);
    tool(&mut h, "Patch");
    assert_eq!(asks(&h), "Select the curves, then press Enter or Finish; Escape cancels.");
    assert!(definition(&h).nodes.iter().all(|n| !matches!(n.operation, Operation::Patch { .. })), "nothing made yet");
    // A click takes a line, a second click on it lets it go.
    click_lines(&mut h, &lines, Modifiers::NONE);
    click_lines(&mut h, &lines[..1], Modifiers::NONE);
    assert_eq!(selected(&h), &lines[1..]);
    click_lines(&mut h, &lines[..1], Modifiers::NONE);
    tool(&mut h, "Finish");
    let patch = last(&h);
    assert!(
        matches!(&patch.operation, Operation::Patch { chain } if chain.ids().len() == 4),
        "{:?} {:?}",
        patch.operation,
        h.state().status
    );
    assert!(!mesh(&h, &patch.id).closed, "a surface");
    assert_eq!(selected(&h), std::slice::from_ref(&patch.id));
    assert_eq!(h.state().active_family().unwrap().modeller.tool, Draw::Modify);
}

#[test]
fn two_loops_drawn_on_parallel_planes_and_selected_loft_to_a_closed_solid() {
    let mut h = modelling();
    own_plane(&mut h, "1b2c3d4e-5f60-4a71-8b92-a3b4c5d6e7f9", "Back", [-1000., -1000., 0.], [1000., -1000., 0.]);
    tool(&mut h, "Line");
    choose(&mut h, "Placement Plane", "Reference Plane : Center (Front/Back)");
    let front = lines_round(&mut h, &[[-400., 0., 200.], [400., 0., 200.], [400., 0., 1000.], [-400., 0., 1000.]]);
    choose(&mut h, "Placement Plane", "Reference Plane : Back");
    let back = lines_round(&mut h, &[[-400., -1000., 200.], [400., -1000., 200.], [400., -1000., 1000.], [-400., -1000., 1000.]]);
    let all: Vec<String> = front.iter().chain(&back).cloned().collect();
    select_lines(&mut h, &all);
    tool(&mut h, "Loft");
    let loft = last(&h);
    assert!(
        matches!(&loft.operation, Operation::Loft { profiles } if profiles.len() == 2 && profiles[0].ids() == front.as_slice() && profiles[1].ids() == back.as_slice()),
        "{:?} {:?}",
        loft.operation,
        h.state().status
    );
    assert!(mesh(&h, &loft.id).closed, "a closed solid");
    assert_eq!(selected(&h), std::slice::from_ref(&loft.id));
}

/// The section square to the rail: 600 across and 600 up round the rail's start, on Center (Left/Right).
const SECTION: [[f64; 3]; 4] = [[0., -300., 200.], [0., 300., 200.], [0., 300., 800.], [0., -300., 800.]];

/// A rail on Center (Front/Back), 500 up from x 0 to 2000, and the section round its start, all drawn as lines one by one: the
/// rail's id and the section's.
fn rail_and_section(h: &mut Harness<BimApp>) -> (String, Vec<String>) {
    tool(h, "Line");
    choose(h, "Placement Plane", "Reference Plane : Center (Front/Back)");
    let rail = line_between(h, [0., 0., 500.], [2000., 0., 500.]);
    choose(h, "Placement Plane", "Reference Plane : Center (Left/Right)");
    (rail, lines_round(h, &SECTION))
}

fn is_sweep(n: &bimcraft_core::adaptive::Node, rail: &str, section: &[String]) -> bool {
    matches!(&n.operation, Operation::Sweep { path, section: Some(s), .. } if path.ids() == [rail.to_string()] && s.ids() == section)
}

#[test]
fn sweep_makes_a_rail_and_a_section_selected_at_once_or_takes_the_rail_then_the_section_picked() {
    let mut h = modelling();
    let (rail, section) = rail_and_section(&mut h);
    // At once: the rail and the section selected, one open run and one closed loop.
    let both: Vec<String> = std::iter::once(rail.clone()).chain(section.iter().cloned()).collect();
    select_lines(&mut h, &both);
    let before = definition(&h);
    tool(&mut h, "Sweep");
    let sweep = last(&h);
    assert!(is_sweep(&sweep, &rail, &section), "{:?} {:?}", sweep.operation, h.state().status);
    assert!(mesh(&h, &sweep.id).closed, "a closed solid");
    assert_eq!(selected(&h), std::slice::from_ref(&sweep.id));
    tool(&mut h, "Undo");
    assert_eq!(definition(&h), before);
    // Picked: the rail, Enter, then the section, Enter. Escape on the section goes back to the rail, picked as it was.
    select_nothing(&mut h);
    tool(&mut h, "Sweep");
    assert_eq!(asks(&h), "Pick the rail's curves, then press Enter or Finish; Escape cancels.");
    click_lines(&mut h, std::slice::from_ref(&rail), Modifiers::NONE);
    key(&mut h, Key::Enter);
    assert_eq!(asks(&h), "Pick the section's curves, then press Enter or Finish; Escape goes back to the rail.");
    assert!(selected(&h).is_empty(), "the section is picked afresh");
    let held = |h: &Harness<BimApp>| match &h.state().active_family().unwrap().modeller.tool {
        Draw::Form { first, .. } => first.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(held(&h), Some(vec![rail.clone()]), "the rail is held, drawn lit, while the section is picked");
    // The rail is taken: a click on it picks nothing.
    click_lines(&mut h, std::slice::from_ref(&rail), Modifiers::NONE);
    assert!(selected(&h).is_empty());
    key(&mut h, Key::Escape);
    assert_eq!(selected(&h), std::slice::from_ref(&rail));
    assert_eq!(held(&h), None);
    key(&mut h, Key::Enter);
    click_lines(&mut h, &section, Modifiers::NONE);
    key(&mut h, Key::Enter);
    let sweep = last(&h);
    assert!(is_sweep(&sweep, &rail, &section), "{:?} {:?}", sweep.operation, h.state().status);
    assert_eq!(selected(&h), std::slice::from_ref(&sweep.id));
    assert_eq!(h.state().active_family().unwrap().modeller.tool, Draw::Modify);
}

#[test]
fn revolve_turns_the_profile_picked_about_the_axis_clicked_after_it() {
    let mut h = modelling();
    tool(&mut h, "Line");
    choose(&mut h, "Placement Plane", "Reference Plane : Center (Front/Back)");
    let axis = line_between(&mut h, [0., 0., 0.], [0., 0., 1500.]);
    let profile = lines_round(&mut h, &[[500., 0., 200.], [1000., 0., 200.], [1000., 0., 800.], [500., 0., 800.]]);
    select_nothing(&mut h);
    tool(&mut h, "Revolve");
    assert_eq!(asks(&h), "Pick the profile's curves, then press Enter or Finish; Escape cancels.");
    click_lines(&mut h, &profile, Modifiers::NONE);
    key(&mut h, Key::Enter);
    assert_eq!(asks(&h), "Click the axis, a straight line in the profile's plane; Escape goes back to the profile.");
    click_lines(&mut h, std::slice::from_ref(&axis), Modifiers::NONE);
    let revolve = last(&h);
    assert!(
        matches!(&revolve.operation, Operation::Revolve { profile: p, axis: a, .. } if p.ids() == profile.as_slice() && *a == axis),
        "{:?} {:?}",
        revolve.operation,
        h.state().status
    );
    assert!(mesh(&h, &revolve.id).closed, "a ring, closed");
    assert_eq!(selected(&h), std::slice::from_ref(&revolve.id));
    assert_eq!(h.state().active_family().unwrap().modeller.tool, Draw::Modify);
}

#[test]
fn swept_blend_takes_the_rail_then_two_sections_and_blends_from_one_to_the_other() {
    let mut h = modelling();
    own_plane(&mut h, "1b2c3d4e-5f60-4a71-8b92-a3b4c5d6e7fa", "End", [2000., -1000., 0.], [2000., 1000., 0.]);
    let (rail, first) = rail_and_section(&mut h);
    choose(&mut h, "Placement Plane", "Reference Plane : End");
    let second = lines_round(&mut h, &[[2000., -250., 250.], [2000., 250., 250.], [2000., 250., 750.], [2000., -250., 750.]]);
    select_nothing(&mut h);
    tool(&mut h, "Swept Blend");
    click_lines(&mut h, std::slice::from_ref(&rail), Modifiers::NONE);
    key(&mut h, Key::Enter);
    assert_eq!(asks(&h), "Pick the sections' curves, two or more closed loops, then press Enter or Finish; Escape goes back to the rail.");
    click_lines(&mut h, &first, Modifiers::NONE);
    click_lines(&mut h, &second, Modifiers::NONE);
    key(&mut h, Key::Enter);
    let blend = last(&h);
    assert!(
        matches!(&blend.operation, Operation::SweptBlend { path, sections } if path.ids() == [rail.clone()] && sections.len() == 2
            && sections[0].ids() == first.as_slice() && sections[1].ids() == second.as_slice()),
        "{:?} {:?}",
        blend.operation,
        h.state().status
    );
    let m = mesh(&h, &blend.id);
    assert!(m.closed, "a closed solid");
    assert_eq!(selected(&h), std::slice::from_ref(&blend.id));
    // From the first section, 600 across the rail, to the second, 500 across (their corners clicked in the view, so to a hundredth
    // of a millimetre).
    let across = |at: f64| {
        let ys: Vec<f64> = m.vertices.iter().filter(|p| (p[0] - at).abs() < 1.).map(|p| p[1]).collect();
        ys.iter().copied().fold(f64::NEG_INFINITY, f64::max) - ys.iter().copied().fold(f64::INFINITY, f64::min)
    };
    assert!((across(0.) - 600.).abs() < 0.01 && (across(2000.) - 500.).abs() < 0.01, "{} and {}", across(0.), across(2000.));
}

/// The tab of the family document's ribbon named `label`, clicked: the topmost of the name.
fn ribbon_tab(h: &mut Harness<BimApp>, label: &str) {
    let at =
        h.get_all_by_label(label).map(|n| n.rect().center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no {label}"));
    click_at(h, at);
}

/// What the tool of the Forms panel in hand holds: the rail, or Revolve's profile, once taken.
fn holds(h: &Harness<BimApp>) -> Option<Vec<String>> {
    match &h.state().active_family().unwrap().modeller.tool {
        Draw::Form { first, .. } => first.clone(),
        other => panic!("no tool of the Forms panel in hand: {other:?}"),
    }
}

/// Whether the ribbon shows a button or a label named `label`.
fn shows(h: &Harness<BimApp>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

/// The rail and the first section of [`rail_and_section`], and a second section 500 across at the rail's end, on a reference
/// plane of the family's own, "End": the rail's id and the sections'.
fn rail_and_two_sections(h: &mut Harness<BimApp>) -> (String, Vec<String>, Vec<String>) {
    own_plane(h, "1b2c3d4e-5f60-4a71-8b92-a3b4c5d6e7fa", "End", [2000., -1000., 0.], [2000., 1000., 0.]);
    let (rail, first) = rail_and_section(h);
    choose(h, "Placement Plane", "Reference Plane : End");
    let second = lines_round(h, &[[2000., -250., 250.], [2000., 250., 250.], [2000., 250., 750.], [2000., -250., 750.]]);
    (rail, first, second)
}

#[test]
fn a_form_tool_started_on_the_create_tab_with_curves_selected_brings_up_finish_and_cancel() {
    let mut h = modelling();
    let (rail, _) = rail_and_section(&mut h);
    select_lines(&mut h, std::slice::from_ref(&rail));
    // The selection's contextual tab is in front, and the tool is started from the Create tab instead.
    ribbon_tab(&mut h, "Create");
    assert!(!shows(&h, "Finish"));
    tool(&mut h, "Sweep");
    assert!(matches!(h.state().active_family().unwrap().modeller.tool, Draw::Form { .. }), "the sweep waits for its section");
    assert!(shows(&h, "Finish") && shows(&h, "Cancel"), "the contextual tab comes up, with Finish and Cancel");
}

#[test]
fn sweep_with_its_rail_and_more_loops_than_it_takes_selected_holds_the_rail_and_keeps_the_loops_picked() {
    let mut h = modelling();
    let (rail, first, second) = rail_and_two_sections(&mut h);
    let all: Vec<String> = std::iter::once(rail.clone()).chain(first.iter().cloned()).chain(second.iter().cloned()).collect();
    select_lines(&mut h, &all);
    let before = definition(&h);
    tool(&mut h, "Sweep");
    assert_eq!(definition(&h), before, "a sweep takes one section: nothing made yet");
    assert_eq!(holds(&h), Some(vec![rail.clone()]), "the one open run is the rail, held");
    let loops: Vec<String> = first.iter().chain(&second).cloned().collect();
    assert_eq!(selected(&h), loops.as_slice(), "the loops stay picked, for the section");
    assert_eq!(asks(&h), "Pick the section's curves, then press Enter or Finish; Escape goes back to the rail.");
    // One loop let go, then Enter: the sweep of the other.
    click_lines(&mut h, &second, Modifiers::NONE);
    key(&mut h, Key::Enter);
    let sweep = last(&h);
    assert!(is_sweep(&sweep, &rail, &first), "{:?} {:?}", sweep.operation, h.state().status);
}

#[test]
fn swept_blend_of_a_rail_and_two_sections_selected_is_made_at_once() {
    let mut h = modelling();
    let (rail, first, second) = rail_and_two_sections(&mut h);
    let all: Vec<String> = std::iter::once(rail.clone()).chain(first.iter().cloned()).chain(second.iter().cloned()).collect();
    select_lines(&mut h, &all);
    tool(&mut h, "Swept Blend");
    let blend = last(&h);
    assert!(
        matches!(&blend.operation, Operation::SweptBlend { path, sections } if path.ids() == [rail.clone()] && sections.len() == 2
            && sections[0].ids() == first.as_slice() && sections[1].ids() == second.as_slice()),
        "{:?} {:?}",
        blend.operation,
        h.state().status
    );
    assert!(mesh(&h, &blend.id).closed, "a closed solid");
    assert_eq!(selected(&h), std::slice::from_ref(&blend.id));
    assert_eq!(h.state().active_family().unwrap().modeller.tool, Draw::Modify);
}

#[test]
fn revolve_of_a_profile_and_a_line_apart_from_it_selected_is_made_at_once_about_that_line() {
    let mut h = modelling();
    tool(&mut h, "Line");
    choose(&mut h, "Placement Plane", "Reference Plane : Center (Front/Back)");
    let axis = line_between(&mut h, [0., 0., 0.], [0., 0., 1500.]);
    let profile = lines_round(&mut h, &[[500., 0., 200.], [1000., 0., 200.], [1000., 0., 800.], [500., 0., 800.]]);
    let other = line_between(&mut h, [1500., 0., 0.], [1500., 0., 1500.]);
    // The axis selected last, after the profile: the one straight line apart from the run of curves.
    let all: Vec<String> = profile.iter().cloned().chain(std::iter::once(axis.clone())).collect();
    select_lines(&mut h, &all);
    let before = definition(&h);
    tool(&mut h, "Revolve");
    let revolve = last(&h);
    assert!(
        matches!(&revolve.operation, Operation::Revolve { profile: p, axis: a, .. } if p.ids() == profile.as_slice() && *a == axis),
        "{:?} {:?}",
        revolve.operation,
        h.state().status
    );
    assert!(mesh(&h, &revolve.id).closed, "a ring, closed");
    assert_eq!(selected(&h), std::slice::from_ref(&revolve.id));
    assert_eq!(h.state().active_family().unwrap().modeller.tool, Draw::Modify);
    // Two lone lines, either of which could be the axis: Revolve waits for its profile, both picked.
    tool(&mut h, "Undo");
    assert_eq!(definition(&h), before);
    let lone = [axis.clone(), other.clone()];
    select_lines(&mut h, &lone);
    tool(&mut h, "Revolve");
    assert_eq!(holds(&h), None);
    assert_eq!(asks(&h), "Pick the profile's curves, then press Enter or Finish; Escape cancels.");
    assert_eq!(selected(&h), lone.as_slice());
}

#[test]
fn revolves_finish_is_greyed_once_its_profile_is_taken_as_its_axis_is_clicked() {
    let mut h = modelling();
    tool(&mut h, "Line");
    choose(&mut h, "Placement Plane", "Reference Plane : Center (Front/Back)");
    let profile = lines_round(&mut h, &[[500., 0., 200.], [1000., 0., 200.], [1000., 0., 800.], [500., 0., 800.]]);
    select_nothing(&mut h);
    tool(&mut h, "Revolve");
    assert!(!h.get_by_label("Finish").accesskit_node().is_disabled(), "Finish takes the profile");
    click_lines(&mut h, &profile, Modifiers::NONE);
    tool(&mut h, "Finish");
    assert_eq!(holds(&h), Some(profile.clone()));
    assert!(h.get_by_label("Finish").accesskit_node().is_disabled(), "the axis is clicked, not finished");
}

#[test]
fn cancel_puts_a_form_tool_down_leaving_the_rail_it_held_and_the_curves_it_picked_selected() {
    let mut h = modelling();
    let (rail, section) = rail_and_section(&mut h);
    select_nothing(&mut h);
    tool(&mut h, "Sweep");
    click_lines(&mut h, std::slice::from_ref(&rail), Modifiers::NONE);
    key(&mut h, Key::Enter);
    click_lines(&mut h, &section[..2], Modifiers::NONE);
    let before = definition(&h);
    tool(&mut h, "Cancel");
    assert_eq!(h.state().active_family().unwrap().modeller.tool, Draw::Modify);
    let left: Vec<String> = std::iter::once(rail.clone()).chain(section[..2].iter().cloned()).collect();
    assert_eq!(selected(&h), left.as_slice(), "the rail it held first, then the curves it picked");
    assert_eq!(definition(&h), before, "nothing made");
}

#[test]
fn escape_while_a_form_tool_picks_its_rail_puts_it_down_leaving_the_curves_picked_selected() {
    let mut h = modelling();
    let (rail, _) = rail_and_section(&mut h);
    select_nothing(&mut h);
    tool(&mut h, "Sweep");
    click_lines(&mut h, std::slice::from_ref(&rail), Modifiers::NONE);
    key(&mut h, Key::Escape);
    assert_eq!(h.state().active_family().unwrap().modeller.tool, Draw::Modify);
    assert_eq!(selected(&h), std::slice::from_ref(&rail));
}

#[test]
fn undo_of_the_rail_a_sweep_holds_takes_the_tool_back_to_asking_for_its_rail() {
    let mut h = modelling();
    // The section first, the rail last: the last step of the document's history.
    tool(&mut h, "Line");
    choose(&mut h, "Placement Plane", "Reference Plane : Center (Left/Right)");
    lines_round(&mut h, &SECTION);
    choose(&mut h, "Placement Plane", "Reference Plane : Center (Front/Back)");
    let rail = line_between(&mut h, [0., 0., 500.], [2000., 0., 500.]);
    select_nothing(&mut h);
    tool(&mut h, "Sweep");
    click_lines(&mut h, std::slice::from_ref(&rail), Modifiers::NONE);
    key(&mut h, Key::Enter);
    assert_eq!(holds(&h), Some(vec![rail.clone()]));
    tool(&mut h, "Undo");
    assert!(definition(&h).nodes.iter().all(|n| n.id != rail), "the rail is undone");
    assert_eq!(holds(&h), None);
    assert_eq!(asks(&h), "Pick the rail's curves, then press Enter or Finish; Escape cancels.");
}

#[test]
fn a_form_tool_started_while_another_holds_its_rail_takes_the_rail_over() {
    let mut h = modelling();
    let (rail, _) = rail_and_section(&mut h);
    select_nothing(&mut h);
    tool(&mut h, "Sweep");
    click_lines(&mut h, std::slice::from_ref(&rail), Modifiers::NONE);
    key(&mut h, Key::Enter);
    tool(&mut h, "Swept Blend");
    assert!(matches!(h.state().active_family().unwrap().modeller.tool, Draw::Form { form: Form::SweptBlend, .. }));
    assert_eq!(holds(&h), Some(vec![rail.clone()]), "the rail the sweep held is the swept blend's");
    assert_eq!(asks(&h), "Pick the sections' curves, two or more closed loops, then press Enter or Finish; Escape goes back to the rail.");
}

#[test]
fn depth_is_in_the_options_bar_for_extrusion_and_the_lines_selected_not_for_the_other_form_tools() {
    let mut h = modelling();
    let (rail, section) = rail_and_section(&mut h);
    select_lines(&mut h, &section);
    assert!(shows(&h, "Depth (mm)"), "lines selected: Extrusion's depth");
    select_nothing(&mut h);
    tool(&mut h, "Sweep");
    click_lines(&mut h, std::slice::from_ref(&rail), Modifiers::NONE);
    assert!(!shows(&h, "Depth (mm)"), "a sweep has no depth");
    key(&mut h, Key::Escape);
    select_nothing(&mut h);
    tool(&mut h, "Extrusion");
    assert!(shows(&h, "Depth (mm)"), "Extrusion's depth");
}

#[test]
fn a_form_tools_finish_is_not_translated_as_a_surfaces_finish() {
    let mut h = modelling();
    four_lines(&mut h);
    select_nothing(&mut h);
    tool(&mut h, "Patch");
    h.state_mut().lang = crate::lang::Lang::Italian;
    h.run();
    assert!(!shows(&h, "Finitura"), "Finish here ends the picking: it is no surface finish");
    assert!(shows(&h, "Finish"), "in English until a translation of its own is given");
}

#[test]
fn a_patch_of_lines_that_do_not_close_says_why_in_the_status_bar_and_makes_nothing() {
    let mut h = modelling();
    tool(&mut h, "Line");
    let open: Vec<String> = (0..3).map(|k| line_between(&mut h, CORNERS[k], CORNERS[k + 1])).collect();
    select_lines(&mut h, &open);
    let before = definition(&h);
    tool(&mut h, "Patch");
    let status = &h.state().status;
    assert!(status.error && status.text.contains("don't close"), "{status:?}");
    assert_eq!(definition(&h), before, "nothing new");
    assert_eq!(selected(&h), open.as_slice(), "the selection as it was");
    assert_eq!(h.state().active_family().unwrap().modeller.tool, Draw::Modify);
}

/// Tab lights every line joined end to end with the one under the pointer; a click takes them all, Ctrl adds them and Shift
/// takes them away. A line apart, and one a tool is in hand over, chain nothing.
#[test]
fn tab_over_a_line_lights_its_chain_and_a_click_takes_it_whole() {
    let mut h = modelling();
    let d = h.state_mut().active_family_mut().unwrap().adaptive.as_mut().unwrap();
    let at = [[0.0; 3], [1000.0, 0.0, 0.0], [1000.0, 1000.0, 0.0], [2000.0, 1000.0, 500.0], [0.0, 2000.0, 0.0], [1000.0, 2000.0, 0.0]];
    let p = at.map(|p| d.add_point(p));
    let chain: Vec<String> = (0..3).map(|i| d.add_chain(&p[i..i + 2], false).unwrap()).collect();
    let apart = d.add_chain(&p[4..6], false).unwrap();
    h.run();
    let sorted = |ids: &[String]| {
        let mut ids = ids.to_vec();
        ids.sort();
        ids
    };
    let lit = |h: &Harness<BimApp>| sorted(&h.state().active_family().unwrap().modeller.chain);
    let (first, last) = ([500.0, 0.0, 0.0], [1500.0, 1000.0, 250.0]);
    tab_at(&mut h, first);
    assert_eq!(lit(&h), sorted(&chain), "the three lines, the last leaving the plane");
    assert!(selected(&h).is_empty(), "Tab selects nothing");
    assert!(h.state().status.text.contains("Chain: 3 lines"), "{}", h.state().status.text);
    hover_model(&mut h, last);
    assert_eq!(lit(&h).len(), 3, "kept along the chain");
    click_model(&mut h, last, Modifiers::NONE);
    assert_eq!(sorted(selected(&h)), sorted(&chain));
    assert!(lit(&h).is_empty());
    // Shift takes the chain away, Ctrl adds it to what is selected.
    tab_at(&mut h, first);
    click_model(&mut h, first, Modifiers::SHIFT);
    assert!(selected(&h).is_empty());
    let alone = [500.0, 2000.0, 0.0];
    tab_at(&mut h, alone);
    assert!(lit(&h).is_empty(), "nothing joins it");
    click_model(&mut h, alone, Modifiers::NONE);
    tab_at(&mut h, first);
    click_model(&mut h, first, Modifiers::COMMAND | Modifiers::CTRL);
    assert_eq!(selected(&h).len(), 4);
    assert!(selected(&h).contains(&apart));
    // The next Tab goes back to the line alone, Shift+Tab to its chain; Escape and leaving let it go.
    tab_at(&mut h, first);
    key(&mut h, Key::Tab);
    assert!(lit(&h).is_empty());
    shift_key(&mut h, Key::Tab);
    assert_eq!(lit(&h).len(), 3);
    key(&mut h, Key::Escape);
    assert!(lit(&h).is_empty());
    tab_at(&mut h, first);
    hover_model(&mut h, alone);
    assert!(lit(&h).is_empty(), "the pointer left it");
    assert_eq!(selected(&h).len(), 4, "the selection as it was");
    tool(&mut h, "Point");
    tab_at(&mut h, first);
    assert!(lit(&h).is_empty(), "Point Element hosts on one line");
}

/// A ring of as many lines as a chain holds, the most an adaptive family's nodes make, is lit whole, and the status bar says no
/// line of it was left out.
#[test]
fn a_chain_of_as_many_lines_as_one_holds_is_not_said_to_be_cut() {
    use bimcraft_core::chain::CHAIN_MAX;
    let mut h = modelling();
    let d = h.state_mut().active_family_mut().unwrap().adaptive.as_mut().unwrap();
    let on = |i: f64| {
        let (sin, cos) = (i * std::f64::consts::TAU / CHAIN_MAX as f64).sin_cos();
        [1500.0 * cos, 1500.0 * sin, 0.0]
    };
    let points: Vec<String> = (0..CHAIN_MAX).map(|i| d.add_point(on(i as f64))).collect();
    for (i, a) in points.iter().enumerate() {
        d.add_chain(&[a.clone(), points[(i + 1) % CHAIN_MAX].clone()], false).unwrap();
    }
    h.run();
    // Near enough that the middle of a line is clear of the points at its ends.
    let m = &mut h.state_mut().active_family_mut().unwrap().modeller;
    m.camera = m.camera.map(|c| bimcraft_core::view3d::Camera { target: on(60.5), scale: 3.0, ..c });
    h.run();
    tab_at(&mut h, on(60.5));
    assert_eq!(h.state().active_family().unwrap().modeller.chain.len(), CHAIN_MAX, "{}", h.state().status.text);
    assert!(h.state().status.text.contains("Chain: 512 lines"), "{}", h.state().status.text);
}

/// Tab joins two lines where a form does: ends half a millimetre apart, which a form leaves open, light no chain.
#[test]
fn tab_lights_a_chain_only_where_a_form_joins_the_lines() {
    let mut h = modelling();
    let d = h.state_mut().active_family_mut().unwrap().adaptive.as_mut().unwrap();
    let mut line = |a: [f64; 3], b: [f64; 3]| {
        let ends = [d.add_point(a), d.add_point(b)];
        d.add_chain(&ends, false).unwrap()
    };
    line([0.0; 3], [1000.0, 0.0, 0.0]);
    line([1000.5, 0.0, 0.0], [1000.5, 1000.0, 0.0]);
    let near = [line([0.0, 1500.0, 0.0], [1000.0, 1500.0, 0.0]), line([1000.005, 1500.0, 0.0], [1000.005, 2500.0, 0.0])];
    h.run();
    let lit = |h: &Harness<BimApp>| h.state().active_family().unwrap().modeller.chain.clone();
    tab_at(&mut h, [500.0, 0.0, 0.0]);
    assert!(lit(&h).is_empty(), "half a millimetre apart: {:?}", lit(&h));
    tab_at(&mut h, [500.0, 1500.0, 0.0]);
    assert_eq!(lit(&h), near, "within a form's reach");
}

/// A chain is taken in the order its lines were drawn, whichever of them the pointer was over: a loft pairs its loops from their
/// first lines, so two loops drawn alike and taken from different sides don't twist.
#[test]
fn a_chain_taken_with_tab_keeps_the_order_its_lines_were_drawn_in() {
    let mut h = modelling();
    let lines = four_lines(&mut h);
    for id in [&lines[2], &lines[0], &lines[3]] {
        select_nothing(&mut h);
        let at = middle(&h, id);
        tab_at(&mut h, at);
        click_model(&mut h, at, Modifiers::NONE);
        assert_eq!(selected(&h), lines.as_slice(), "from `{id}`");
    }
}

// ---------- before the click: what a placing tool would make, at the pointer ----------

/// What the modelling view shows a click of the tool in hand would make, before it: where the point would stand, and whether it
/// is hosted.
fn placing(h: &Harness<BimApp>) -> Option<([f64; 3], bool)> {
    h.state().active_family().and_then(|e| e.modeller.placing)
}

fn same(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
}

/// The point a click made: the one node `after` has that `before` hadn't, where it is and what it is.
fn made_point(before: &Definition, after: &Definition) -> ([f64; 3], Operation) {
    let new = after.nodes.iter().find(|n| !before.nodes.iter().any(|b| b.id == n.id)).expect("a point made");
    let r = after.evaluate(&Default::default(), &after.preview);
    (r.origin(&new.id).expect("it evaluates"), new.operation.clone())
}

#[test]
fn point_element_shows_the_point_a_click_would_make_where_it_would_make_it() {
    let mut h = modelling();
    tool(&mut h, "Point");
    // On the work plane, under the pointer.
    let at = [700., 400., 0.];
    hover_model(&mut h, at);
    let (shown, hosted) = placing(&h).expect("the point shown at the pointer before the click");
    assert!(!hosted, "on Ref. Level: a point of its own");
    assert!((shown[0] - at[0]).abs() < 5. && (shown[1] - at[1]).abs() < 5. && shown[2].abs() < 1e-9, "{shown:?}");
    let before = definition(&h);
    click_model(&mut h, at, Modifiers::NONE);
    let (made, _) = made_point(&before, &definition(&h));
    assert!(same(made, shown), "made at {made:?}, shown at {shown:?}");
    // Over the point just made: on it.
    hover_model(&mut h, made);
    let (on, _) = placing(&h).expect("shown on the point under the pointer");
    assert!(same(on, made), "{on:?} on {made:?}");
    let before = definition(&h);
    click_model(&mut h, made, Modifiers::NONE);
    assert!(same(made_point(&before, &definition(&h)).0, on));
    // Off the view nothing, and nothing once Escape has put Modify in hand.
    h.hover_at(pos2(5., 5.));
    h.run();
    assert_eq!(placing(&h), None, "the pointer off the view");
    hover_model(&mut h, at);
    assert!(placing(&h).is_some());
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(placing(&h), None, "Escape: Modify");
}

#[test]
fn over_a_line_point_element_shows_the_hosted_point_its_click_makes() {
    let mut h = modelling();
    tool(&mut h, "Line");
    click_model(&mut h, [0., 0., 0.], Modifiers::NONE);
    click_model(&mut h, [2000., 0., 0.], Modifiers::NONE);
    h.key_press(Key::Enter);
    h.run();
    tool(&mut h, "Point");
    hover_model(&mut h, [700., 0., 0.]);
    let (shown, hosted) = placing(&h).expect("shown on the line");
    assert!(hosted, "hosted on the line: drawn smaller");
    // On the line, whose ends the clicks put a hair off the x axis (a pixel taken back onto the work plane).
    assert!((shown[0] - 700.).abs() < 10. && shown[1].abs() < 0.01 && shown[2].abs() < 1e-6, "{shown:?}");
    let before = definition(&h);
    click_model(&mut h, [700., 0., 0.], Modifiers::NONE);
    let (made, operation) = made_point(&before, &definition(&h));
    assert!(matches!(operation, Operation::Point { host: Host::Curve { .. }, .. }), "{operation:?}");
    assert!(same(made, shown), "made at {made:?}, shown at {shown:?}");
}

#[test]
fn line_shows_its_first_point_before_the_click_and_then_the_next_its_band_ends_on() {
    let mut h = modelling();
    tool(&mut h, "Line");
    let a = [300., 200., 0.];
    hover_model(&mut h, a);
    let (first, hosted) = placing(&h).expect("the first point shown before the click");
    assert!(!hosted && (first[0] - a[0]).abs() < 5. && (first[1] - a[1]).abs() < 5., "{first:?}");
    let before = definition(&h);
    click_model(&mut h, a, Modifiers::NONE);
    assert!(same(made_point(&before, &definition(&h)).0, first));
    // The chain under way: the next point at the pointer, where the band from the first ends.
    let b = [1500., 200., 0.];
    hover_model(&mut h, b);
    let (next, _) = placing(&h).expect("the next point shown");
    assert!((next[0] - b[0]).abs() < 5. && (next[1] - b[1]).abs() < 5., "{next:?}");
    let before = definition(&h);
    click_model(&mut h, b, Modifiers::NONE);
    assert!(same(made_point(&before, &definition(&h)).0, next));
}

/// What a plan shows before a click of the Component tool: the next adaptive point, and its number.
fn next_point(h: &Harness<BimApp>) -> Option<([f64; 3], u32)> {
    h.state().place_preview.next.get()
}

/// The instance a plan shows stretched to the pointer.
fn shown_instance(h: &Harness<BimApp>) -> Option<bimcraft_core::model::Component> {
    h.state().place_preview.component.borrow().clone()
}

/// The pointer over the plan at model point `p`.
fn hover_plan(h: &mut Harness<BimApp>, p: P2) {
    let at = h.state().screen(p);
    h.hover_at(at);
    h.run();
}

#[test]
fn in_a_plan_an_adaptive_components_next_point_and_the_instance_follow_the_pointer_before_each_click() {
    let mut h = placing_the_panel();
    let corners = [P2(0., 0.), P2(3000., 500.), P2(3200., 2500.), P2(-200., 2000.)];
    let mut shown: Vec<[f64; 3]> = Vec::new();
    for (k, p) in corners.iter().enumerate() {
        hover_plan(&mut h, *p);
        let (at, n) = next_point(&h).unwrap_or_else(|| panic!("point {} shown before its click", k + 1));
        assert_eq!(n, k as u32 + 1);
        assert!((at[0] - p.0).abs() < 1.0 && (at[1] - p.1).abs() < 1.0 && at[2].abs() < 1e-9, "point {n} shown at {at:?} for {p:?}");
        // The instance stretched to the pointer, before the first click too: the points clicked, and every other at it.
        let c = shown_instance(&h).unwrap_or_else(|| panic!("the instance shown before click {n}"));
        let m = &h.state().session.model;
        for (i, f) in m.adaptive_points(&c) {
            let want = shown.get(i as usize - 1).copied().unwrap_or(at);
            assert!(same(f.origin, want), "point {i} of the instance shown at {:?}, not {want:?}", f.origin);
        }
        // Three clicked and the fourth at the pointer, the panel is drawn. (With two, its third and fourth points are one, and
        // its profile, a side short, draws nothing.)
        if k == 3 {
            assert!(h.state().place_preview.painted.get() > 0, "the panel sketched");
        }
        shown.push(at);
        click(&mut h, *p);
    }
    let placed = instances(&h);
    assert_eq!(placed.len(), 1, "the fourth click places it");
    for ((n, at), want) in placed[0].iter().zip(&shown) {
        assert!(same(*at, *want), "point {n} placed at {at:?}, shown at {want:?}");
    }
    // Placed: the next instance at the pointer, every point of it there.
    let all_at_pointer = |h: &Harness<BimApp>| {
        let (at, _) = next_point(h).expect("the next point");
        let c = shown_instance(h).expect("the next instance");
        h.state().session.model.adaptive_points(&c).iter().all(|(_, f)| same(f.origin, at))
    };
    hover_plan(&mut h, P2(5000., 5000.));
    assert_eq!(next_point(&h).map(|(_, n)| n), Some(1));
    assert!(all_at_pointer(&h));
    // Escape forgets the point clicked: the preview starts again at point 1. Another tool: nothing.
    click(&mut h, P2(5000., 5000.));
    hover_plan(&mut h, P2(6000., 5000.));
    assert_eq!(next_point(&h).map(|(_, n)| n), Some(2));
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(next_point(&h).map(|(_, n)| n), Some(1));
    assert!(all_at_pointer(&h), "the point clicked forgotten");
    h.state_mut().set_tool(Tool::Modify);
    h.run();
    assert_eq!(next_point(&h), None);
    assert!(shown_instance(&h).is_none());
}

/// A two-point family: a wall 300 high and 100 thick from its point 1 to its point 2.
fn two_point() -> Definition {
    use bimcraft_core::adaptive::{Appearance, Frame, Node, OrientsTo, Transform};
    use bimcraft_core::family::Expr;
    let node = |id: &str, operation| Node { id: id.into(), name: id.into(), operation, appearance: Appearance::default() };
    let mut nodes = Vec::new();
    for (n, at) in [(1, [0., 0., 0.]), (2, [2000., 0., 0.])] {
        let host = Host::Adaptive { number: n, frame: Frame::at(at), orients: OrientsTo::Instance };
        nodes.push(node(&format!("p{n}"), Operation::Point { host, transform: Transform::default() }));
        let up = Transform { offset: [0., 0., 300.].map(Expr::Number), rotation: Default::default() };
        nodes.push(node(&format!("q{n}"), Operation::Point { host: Host::Frame { point: format!("p{n}") }, transform: up }));
    }
    let outline = ["p1", "p2", "q2", "q1"].map(String::from).to_vec();
    nodes.push(node("outline", Operation::Polyline { points: outline, closed: true }));
    nodes.push(node("wall", Operation::Extrude { chain: "outline".into(), distance: Expr::Number(100.), direction: None }));
    Definition { nodes, ..Definition::default() }
}

#[test]
fn in_a_plan_a_two_point_components_preview_reaches_from_its_first_point_to_the_pointer() {
    let mut h = app("");
    h.state_mut().session.execute("family", &json!({"name": "Rail", "types": {"A": {}}, "adaptive": two_point()})).unwrap();
    h.state_mut().component = Some(("Rail".into(), "A".into()));
    h.state_mut().set_tool(Tool::Component);
    h.run();
    click(&mut h, P2(0., 0.));
    let pointer = P2(3000., 1000.);
    hover_plan(&mut h, pointer);
    assert_eq!(next_point(&h).map(|(_, n)| n), Some(2));
    let reach = h.state().place_preview.reach.get().expect("the instance sketched");
    for p in [P2(0., 0.), pointer] {
        let at = h.state().screen(p);
        assert!(reach.expand(4.0).contains(at), "the sketch, {reach:?}, reaches {p:?} at {at:?}");
    }
}

/// Every shape the last frame painted, in the order it was painted, groups opened up.
pub(super) fn painted_shapes(h: &Harness<BimApp>) -> Vec<egui::Shape> {
    fn walk(s: &egui::Shape, out: &mut Vec<egui::Shape>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            s => out.push(s.clone()),
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    out
}

/// Where the band Line draws from screen point `from` ends, if one is drawn: its thin accent segment.
fn band_end(h: &Harness<BimApp>, from: Pos2) -> Option<Pos2> {
    let accent = crate::style::canvas_pal().accent;
    painted_shapes(h).into_iter().find_map(|s| match s {
        egui::Shape::LineSegment { points: [a, b], stroke } if stroke.width == 1.0 && stroke.color == accent && a.distance(from) < 0.5 => {
            Some(b)
        }
        _ => None,
    })
}

#[test]
fn line_with_shift_shows_the_point_held_square_and_its_band_ends_on_the_point_shown() {
    let mut h = modelling();
    // A point off the axes of the first, for the pointer to go over.
    let d = h.state_mut().active_family_mut().unwrap().adaptive.as_mut().unwrap();
    d.add_point([1200., 900., 0.]);
    h.run();
    let screen = |h: &Harness<BimApp>, p: [f64; 3]| h.state().active_family().unwrap().modeller.screen(p);
    tool(&mut h, "Line");
    let before = definition(&h);
    click_model(&mut h, [0., 0., 0.], Modifiers::NONE);
    let (first, _) = made_point(&before, &definition(&h));
    let from = screen(&h, first);
    // Over the other point: the next is that point, and the band ends on it, not at the pointer beside it.
    let pointer = screen(&h, [1200., 900., 0.]) + vec2(3., -2.);
    h.hover_at(pointer);
    h.run();
    let (on, _) = placing(&h).expect("the point under the pointer shown");
    assert!(same(on, [1200., 900., 0.]), "{on:?}");
    let end = band_end(&h, from).expect("the band drawn");
    assert!(end.distance(screen(&h, on)) < 0.5, "the band ends on the point shown, {end:?}, not at the pointer {pointer:?}");
    // Shift held: the next point square to the first, along its x axis, the band ending on it, and the click making it there.
    h.event(Event::ModifiersChanged(Modifiers::SHIFT));
    h.run();
    let off = [1500., 200., 0.];
    hover_model(&mut h, off);
    let (held, _) = placing(&h).expect("the point held square shown");
    assert!((held[1] - first[1]).abs() < 1e-6 && (held[0] - 1500.).abs() < 5. && held[2].abs() < 1e-6, "held square: {held:?}");
    let end = band_end(&h, from).expect("the band drawn");
    assert!(end.distance(screen(&h, held)) < 0.5, "the band ends on the point held, {end:?}");
    assert!(end.distance(screen(&h, off)) > 5., "not at the pointer");
    let before = definition(&h);
    click_model(&mut h, off, Modifiers::SHIFT);
    let (made, _) = made_point(&before, &definition(&h));
    assert!(same(made, held), "made at {made:?}, shown at {held:?}");
}

/// The four-point panel placed with its points `at`, by the command a fourth click runs.
fn panel_at(h: &mut Harness<BimApp>, at: [[f64; 3]; 4]) {
    let frames: serde_json::Map<String, Value> =
        at.iter().enumerate().map(|(k, p)| ((k + 1).to_string(), json!(bimcraft_core::adaptive::Frame::at(*p)))).collect();
    let placement = json!({"adaptive": {"frames": frames}});
    h.state_mut().session.execute("adaptive_place", &json!({"family": "Adaptive panel", "type": "A", "placements": [placement]})).unwrap();
    h.run();
}

#[test]
fn in_a_plan_the_next_point_goes_on_another_instances_point_in_reach_at_its_height_marked_as_a_snap() {
    let mut h = placing_the_panel();
    // Another panel, its third point 800 up.
    panel_at(&mut h, [[5000., 0., 0.], [7000., 0., 0.], [7000., 2000., 800.], [5000., 2000., 0.]]);
    let raised = instances(&h)[0][2].1;
    assert!((raised[2] - 800.).abs() < 1e-6, "{raised:?}");
    let mark = h.state().screen(P2(raised[0], raised[1]));
    let near = mark + vec2(4., -3.);
    h.hover_at(near);
    h.run();
    let (at, n) = next_point(&h).expect("the next point shown");
    assert_eq!((at, n), (raised, 1), "on the other's third point, at its height");
    // Marked as a plan marks a snap: an endpoint's square on the point, and what it is.
    let square = |h: &Harness<BimApp>| {
        painted_shapes(h)
            .iter()
            .any(|s| matches!(s, egui::Shape::Rect(r) if (r.rect.width() - 11.).abs() < 0.01 && r.rect.center().distance(mark) < 0.01))
    };
    assert!(square(&h), "an endpoint's square on the point");
    assert!(painted_text(&h).iter().any(|t| t.starts_with("Adaptive Point")), "named: {:?}", painted_text(&h));
    // The points a click snaps to are worked out for the model once, not as the pointer moves.
    let builds = h.state().place_preview.snap_builds.get();
    for by in [vec2(-3., 4.), vec2(1., 1.), vec2(4., -3.)] {
        h.hover_at(mark + by);
        h.run();
    }
    assert_eq!(h.state().place_preview.snap_builds.get(), builds, "kept while the model is the same");
    // Where it was shown, the click puts it.
    click_at(&mut h, near);
    assert_eq!(h.state().adaptive_clicks, vec![raised]);
    // Off every instance's points: the plan's own snap, as every placing tool shows it.
    hover_plan(&mut h, P2(2000., 4000.));
    assert!(!square(&h), "no square off the point");
    let found = h.state().canvas.found.get().expect("the plan's snap shown");
    let (at, n) = next_point(&h).expect("the next point shown");
    assert_eq!(n, 2);
    assert!((at[0] - found.at.0).abs() < 1e-9 && (at[1] - found.at.1).abs() < 1e-9, "at the snap shown: {at:?}, {found:?}");
    // The model changed: they are worked out again.
    h.state_mut().session.execute("wall", &json!({"points": [[20000, 0], [25000, 0]]})).unwrap();
    hover_plan(&mut h, P2(2100., 4000.));
    assert_eq!(h.state().place_preview.snap_builds.get(), builds + 1, "worked out again for the model edited");
}

#[test]
fn in_a_plan_after_an_undo_the_next_point_goes_on_no_point_of_what_the_undo_took_away() {
    let mut h = placing_the_panel();
    for p in [P2(0., 0.), P2(3000., 500.), P2(3200., 2500.), P2(-200., 2000.)] {
        click(&mut h, p);
    }
    let third = instances(&h)[0][2].1;
    // The next instance's first point clicked; over the first's third point, the second goes on it.
    click(&mut h, P2(6000., 6000.));
    let pointer = h.state().screen(P2(third[0], third[1])) + vec2(3., 3.);
    h.hover_at(pointer);
    h.run();
    assert_eq!(next_point(&h), Some((third, 2)));
    // Undone, the first is gone, and its points with it: the second point at the pointer, where a click puts it.
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert!(instances(&h).is_empty(), "undone: {}", h.state().status.text);
    h.hover_at(pointer);
    h.run();
    let (at, n) = next_point(&h).expect("still placing");
    assert_eq!(n, 2, "the point clicked kept");
    assert!(!same(at, third), "not on a point undone: {at:?}");
    let shown = shown_instance(&h).expect("the instance shown");
    let first = h.state().session.model.adaptive_points(&shown)[0].1.origin;
    assert!(same(first, h.state().adaptive_clicks[0]), "from the point clicked: {first:?}");
    click_at(&mut h, pointer);
    assert_eq!(h.state().adaptive_clicks.get(1), Some(&at), "the click puts it where it was shown");
}

#[test]
fn another_family_chosen_in_the_type_selector_while_placing_starts_its_points_again() {
    let mut h = placing_the_panel();
    h.state_mut().session.execute("family", &json!({"name": "Rail", "types": {"A": {}, "B": {}}, "adaptive": two_point()})).unwrap();
    h.run();
    click(&mut h, P2(0., 0.));
    click(&mut h, P2(3000., 0.));
    assert_eq!(h.state().adaptive_clicks.len(), 2);
    // The rail chosen: the panel's points are not the rail's, so it starts at its point 1, and shows the rail.
    press(&mut h, "Type Selector");
    // It may lie below the list's fold.
    browse(&mut h, "Rail: A");
    assert_eq!(h.state().component, Some(("Rail".into(), "A".into())));
    assert!(h.state().adaptive_clicks.is_empty(), "the panel's points let go: {:?}", h.state().adaptive_clicks);
    hover_plan(&mut h, P2(1000., 1000.));
    assert_eq!(next_point(&h).map(|(_, n)| n), Some(1));
    assert_eq!(shown_instance(&h).map(|c| c.family), Some("Rail".to_string()));
    // Its own two clicks place it, and nothing of the panel.
    click(&mut h, P2(1000., 1000.));
    hover_plan(&mut h, P2(4000., 1000.));
    assert_eq!(next_point(&h).map(|(_, n)| n), Some(2));
    click(&mut h, P2(4000., 1000.));
    let placed: Vec<String> = h
        .state()
        .session
        .model
        .elements
        .values()
        .filter_map(|e| if let Element::Component(c) = e { Some(c.family.clone()) } else { None })
        .collect();
    assert_eq!(placed, ["Rail"], "{}", h.state().status.text);
    // Another type of the same family keeps the point clicked.
    click(&mut h, P2(6000., 0.));
    press(&mut h, "Type Selector");
    browse(&mut h, "Rail: B");
    assert_eq!(h.state().component, Some(("Rail".into(), "B".into())));
    assert_eq!(h.state().adaptive_clicks.len(), 1, "the rail's point kept for its other type");
}

/// The points clicked let go with the family they were clicked for, the note asking for the next of them goes too: it named a
/// point of a family no longer in hand. A note of anything else stays.
#[test]
fn another_family_chosen_while_placing_takes_away_the_note_asking_for_the_next_point() {
    let mut h = placing_the_panel();
    h.state_mut().session.execute("family", &json!({"name": "Rail", "types": {"A": {}}, "adaptive": two_point()})).unwrap();
    h.run();
    click(&mut h, P2(0., 0.));
    click(&mut h, P2(3000., 0.));
    assert_eq!(h.state().status.text, "Adaptive point 2 placed: click point 3 of 4.");
    press(&mut h, "Type Selector");
    browse(&mut h, "Rail: A");
    assert!(h.state().adaptive_clicks.is_empty());
    assert_eq!(h.state().status.text, "", "no note of the panel's points");
    // Another tool chosen lets the points go, and the note with them.
    click(&mut h, P2(0., 0.));
    assert_eq!(h.state().status.text, "Adaptive point 1 placed: click point 2 of 2.");
    h.state_mut().set_tool(Tool::Wall(Vec::new()));
    h.run();
    assert_eq!(h.state().status.text, "", "no note of the rail's points with Wall in hand");
    h.state_mut().set_tool(Tool::Component);
    h.run();
    // Loaded again with another count by an agent, past the window: the points go, and what the status says of it stays.
    click(&mut h, P2(0., 0.));
    h.state_mut().status = crate::Status { text: "Said by another".into(), error: true };
    h.state_mut().session.execute("family", &json!({"name": "Rail", "adaptive": one_point()})).unwrap();
    h.run();
    assert!(h.state().adaptive_clicks.is_empty());
    assert_eq!(h.state().status.text, "Said by another");
}

/// The family being placed renamed in its document and loaded: the same family, so its placement goes on under the new name
/// with the points clicked, rather than with the project's first family.
#[test]
fn the_family_being_placed_renamed_in_its_document_and_loaded_goes_on_being_placed_with_its_points() {
    let mut h = placing_the_panel();
    h.set_size(vec2(1800., 1000.));
    h.state_mut().session.execute("family", &json!({"name": "Aaa", "types": {"A": {}}, "adaptive": two_point()})).unwrap();
    h.run();
    click(&mut h, P2(0., 0.));
    click(&mut h, P2(3000., 0.));
    let clicked = h.state().adaptive_clicks.clone();
    assert_eq!(clicked.len(), 2);
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    type_into(&mut h, "Family name", "Glass panel");
    h.get_by_label("Close Family").focus();
    h.run();
    press(&mut h, "Load into Project");
    let families = &h.state().session.model.families;
    assert!(families.contains_key("Glass panel") && !families.contains_key("Adaptive panel"), "{}", h.state().status.text);
    assert_eq!(h.state().placing(), Some(("Glass panel".into(), "A".into())), "still the panel in hand");
    assert_eq!(h.state().adaptive_clicks, clicked, "its points kept");
    click(&mut h, P2(3000., 3000.));
    click(&mut h, P2(0., 3000.));
    let placed: Vec<String> = h
        .state()
        .session
        .model
        .elements
        .values()
        .filter_map(|e| if let Element::Component(c) = e { Some(c.family.clone()) } else { None })
        .collect();
    assert_eq!(placed, ["Glass panel"], "{}", h.state().status.text);
}

/// A one-point family: a post 400 square and 1000 tall, its point in the middle of its foot.
fn one_point() -> Definition {
    use bimcraft_core::adaptive::{Appearance, Frame, Node, OrientsTo, Transform};
    use bimcraft_core::family::Expr;
    let node = |id: &str, operation| Node { id: id.into(), name: id.into(), operation, appearance: Appearance::default() };
    let host = Host::Adaptive { number: 1, frame: Frame::at([0., 0., 0.]), orients: OrientsTo::Instance };
    let mut nodes = vec![node("p1", Operation::Point { host, transform: Transform::default() })];
    for (id, x, y) in [("a", -200., -200.), ("b", 200., -200.), ("c", 200., 200.), ("d", -200., 200.)] {
        let by = Transform { offset: [x, y, 0.].map(Expr::Number), rotation: Default::default() };
        nodes.push(node(id, Operation::Point { host: Host::Frame { point: "p1".into() }, transform: by }));
    }
    let foot = ["a", "b", "c", "d"].map(String::from).to_vec();
    nodes.push(node("foot", Operation::Polyline { points: foot, closed: true }));
    nodes.push(node("post", Operation::Extrude { chain: "foot".into(), distance: Expr::Number(1000.), direction: None }));
    Definition { nodes, ..Definition::default() }
}

/// The app placing the one-point post.
pub(super) fn placing_a_post(script: &str) -> Harness<'static, BimApp> {
    let mut h = app(script);
    h.set_size(vec2(1800., 1000.));
    h.state_mut().session.execute("family", &json!({"name": "Post", "types": {"A": {}}, "adaptive": one_point()})).unwrap();
    h.state_mut().component = Some(("Post".into(), "A".into()));
    h.state_mut().set_tool(Tool::Component);
    h.run();
    h
}

#[test]
fn in_a_plan_a_one_point_family_stands_whole_at_the_pointer_before_its_click() {
    let mut h = placing_a_post("");
    let pointer = P2(2000., 1000.);
    hover_plan(&mut h, pointer);
    let (at, n) = next_point(&h).expect("its point shown");
    assert_eq!(n, 1);
    assert_eq!(shown_instance(&h).map(|c| c.family), Some("Post".to_string()), "the post shown whole before its click");
    assert!(h.state().place_preview.painted.get() > 0, "sketched");
    let reach = h.state().place_preview.reach.get().expect("sketched");
    for corner in [P2(1800., 800.), P2(2200., 1200.)] {
        let s = h.state().screen(corner);
        assert!(reach.expand(2.0).contains(s), "the sketch, {reach:?}, reaches its foot's corner {corner:?} at {s:?}");
    }
    click(&mut h, pointer);
    let placed = instances(&h);
    assert_eq!(placed.len(), 1, "its one click places it: {}", h.state().status.text);
    assert!(same(placed[0][0].1, at), "placed at {:?}, shown at {at:?}", placed[0][0].1);
}

#[test]
fn in_a_plan_a_view_changed_sketches_the_instance_shown_again_without_building_it_again() {
    let mut h = app("");
    h.state_mut().session.execute("family", &json!({"name": "Rail", "types": {"A": {}}, "adaptive": two_point()})).unwrap();
    // Another rail, whose second point the pointer rests on.
    let frames =
        json!({"1": bimcraft_core::adaptive::Frame::at([0., 3000., 0.]), "2": bimcraft_core::adaptive::Frame::at([3000., 1000., 0.])});
    h.state_mut()
        .session
        .execute("adaptive_place", &json!({"family": "Rail", "type": "A", "placements": [{"adaptive": {"frames": frames}}]}))
        .unwrap();
    h.state_mut().component = Some(("Rail".into(), "A".into()));
    h.state_mut().set_tool(Tool::Component);
    h.run();
    let target = instances(&h)[0][1].1;
    click(&mut h, P2(0., 0.));
    hover_plan(&mut h, P2(target[0], target[1]));
    assert_eq!(next_point(&h), Some((target, 2)));
    let reach = h.state().place_preview.reach.get().expect("sketched");
    let built = h.state().place_preview.shape_builds.get();
    // Zoomed in twice about the point, the pointer on it there: the same instance, drawn at the new scale from what was built.
    let key = h.state().plan_key().unwrap();
    let v = h.state().canvas.view(key).unwrap();
    h.state_mut().canvas.set_view(key, target[0], target[1], v.scale * 2.);
    let on = h.state().screen(P2(target[0], target[1]));
    h.hover_at(on);
    h.run();
    assert_eq!(next_point(&h), Some((target, 2)));
    let zoomed = h.state().place_preview.reach.get().expect("sketched again");
    assert!(zoomed.width() > reach.width() * 1.5, "drawn at the new scale: {reach:?}, then {zoomed:?}");
    assert_eq!(h.state().place_preview.shape_builds.get(), built, "not built again");
}

/// The Rail family, two points and types A and B, loaded as `name`.
fn load_rail(h: &mut Harness<BimApp>, name: &str) {
    let rail = json!({"name": name, "types": {"A": {}, "B": {}}, "adaptive": two_point()});
    h.state_mut().session.execute("family", &rail).unwrap();
    h.run();
}

#[test]
fn another_type_keeps_the_points_of_a_family_the_tool_took_by_itself() {
    let mut h = placing_the_panel();
    // Nothing chosen: the tool places the first family there is.
    load_rail(&mut h, "A rail");
    h.state_mut().component = None;
    h.run();
    assert_eq!(h.state().placing(), Some(("A rail".into(), "A".into())));
    click(&mut h, P2(0., 0.));
    h.state_mut().place_type(Some(("A rail".into(), "B".into())));
    h.run();
    assert_eq!(h.state().adaptive_clicks.len(), 1, "another type of the same family");
}

#[test]
fn renaming_the_family_in_hand_keeps_its_points() {
    let mut h = placing_the_panel();
    click(&mut h, P2(0., 0.));
    // Its row in the Project Browser, where F2 opens the name.
    press(&mut h, "List Families");
    type_into(&mut h, "Search the Project Browser", "Adaptive panel");
    h.state_mut().begin_browser_rename(Some(crate::browser::Ren::Family("Adaptive panel".into())));
    h.run();
    type_into(&mut h, "New name", "Glass panel");
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(h.state().placing(), Some(("Glass panel".into(), "A".into())), "{}", h.state().status.text);
    assert_eq!(h.state().adaptive_clicks.len(), 1, "the same family under another name");
}

#[test]
fn points_clicked_go_with_the_family_an_undo_takes_away() {
    let mut h = placing_the_panel();
    load_rail(&mut h, "Rail");
    h.state_mut().component = Some(("Rail".into(), "A".into()));
    click(&mut h, P2(0., 0.));
    assert_eq!(h.state().adaptive_clicks.len(), 1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert!(!h.state().session.model.families.contains_key("Rail"), "undone: {}", h.state().status.text);
    assert_eq!(h.state().placing(), Some(("Adaptive panel".into(), "A".into())));
    assert!(h.state().adaptive_clicks.is_empty(), "the rail's point is not the panel's");
}

#[test]
fn points_clicked_go_when_their_family_comes_back_with_another_count() {
    let mut h = placing_the_panel();
    click(&mut h, P2(0., 0.));
    click(&mut h, P2(3000., 0.));
    let post = json!({"name": "Adaptive panel", "types": {"A": {}}, "adaptive": one_point()});
    h.state_mut().session.execute("family", &post).unwrap();
    h.run();
    assert_eq!(h.state().adaptive_count(), Some(1));
    assert!(h.state().adaptive_clicks.is_empty(), "two points clicked for a family of one");
    click(&mut h, P2(1000., 1000.));
    assert_eq!(instances(&h).len(), 1, "one click places it: {}", h.state().status.text);
}

#[test]
fn a_mark_filling_stops_when_the_next_point_goes_on_another_instances() {
    let mut h = placing_the_panel();
    panel_at(&mut h, [[5000., 0., 0.], [7000., 0., 0.], [7000., 2000., 0.], [5000., 2000., 0.]]);
    let filling = crate::guide_refs::Dwell {
        key: crate::guide_refs::PinKey::Point { x: 0, y: 0, kind: 0, id: None },
        from: (0., 0.),
        start: 0.,
        marked: false,
    };
    h.state().canvas.dwell.set(Some(filling));
    h.state().canvas.dwell_view.set(Some((pos2(50., 50.), 0.5)));
    let on = h.state().screen(P2(7000., 2000.)) + vec2(3., 2.);
    h.hover_at(on);
    h.run();
    assert_eq!(next_point(&h), Some(([7000., 2000., 0.], 1)), "on the other's point");
    assert!(h.state().canvas.dwell.get().is_none(), "the mark stops filling");
    assert!(h.state().canvas.dwell_view.get().is_none(), "and its ring goes");
}

#[test]
fn the_points_a_click_snaps_to_are_kept_for_each_view_s_model() {
    // A plan and a 3D view tiled, one with elements hidden for now, draw two models: neither puts the other's points out.
    let h = placing_the_panel();
    let preview = crate::place_preview::PlacePreview::default();
    let one = h.state().session.model.clone();
    let two = std::sync::Arc::new((*one).clone());
    for _ in 0..3 {
        preview.snaps(&one);
        preview.snaps(&two);
    }
    assert_eq!(preview.snap_builds.get(), 2);
}
