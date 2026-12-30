//! An adaptive family modelled in the Family Editor's view as in Revit's: points clicked on the work plane, a closed profile
//! drawn through them, a solid form made of it, the points made adaptive in order, a point dragged by its gizmo, and the
//! family applied to the project.

use super::*;
use crate::adaptive_view::Draw;
use bimcraft_core::adaptive::{Definition, Evaluated, Host, Operation};
use bimcraft_core::family::Category;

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

/// A button of the family document's ribbon (or the title bar's Undo), as a user finds it: Point and Line on the Create tab,
/// Create Solid Form as Create Form's Solid Form, the rest on the tab in front. Of two of a name, the ribbon's: the Modify tool
/// under the Modify tab, Delete over the Delete of the element's Properties.
fn tool(h: &mut Harness<BimApp>, label: &str) {
    let lowest = |h: &Harness<BimApp>, label: &str| {
        h.get_all_by_label(label).map(|n| n.rect().center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no {label}"))
    };
    let label = if label == "Point" { "Point Element" } else { label };
    if matches!(label, "Point Element" | "Line") {
        let tab = h.get_all_by_label("Create").map(|n| n.rect().center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        click_at(h, tab);
    }
    if label == "Create Solid Form" {
        let at = lowest(h, "Create Form");
        click_at(h, at);
        h.get_by_label("Solid Form").click();
        h.run();
        return;
    }
    let at = if label == "Modify" {
        lowest(h, label)
    } else {
        h.get_all_by_label(label).map(|n| n.rect().center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no {label}"))
    };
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
    tool(&mut h, "Create Solid Form");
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
    // Point 1 alone: Properties shows what Revit's palette does, with Revit's defaults.
    click_model(&mut h, CORNERS[0], Modifiers::NONE);
    assert!(h.query_by_label("Adaptive Component").is_some());
    for (field, value) in [
        ("Point", "Placement Point (Adaptive)"),
        ("Orients to", "Instance (xyz)"),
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

/// Where the family document shows point `point`, as it evaluates its test placement.
fn shown_at(h: &Harness<BimApp>, point: &str) -> [f64; 3] {
    let ed = h.state().active_family().unwrap();
    let d = ed.adaptive.as_ref().unwrap();
    d.evaluate(&ed.values(), &d.preview).origin(point).unwrap()
}

#[test]
fn replay_instance_of_a_copy_on_its_familys_test_placement_shows_it_where_the_project_does() {
    // A copy placed without frames of its own stands on its family's test placement, here with point 3 raised 500 over the
    // frame the family defines it on. Replayed, the document takes that test placement, the project's (with a frame for each
    // point), not the family's frames nor its own test placement as edited and not loaded (point 3 at 1000): point for point it
    // evaluates what the project does, point 3 at 740, not at 240 nor at 1000.
    let mut h = panel_on_a_test_placement();
    let id = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0]}));
    h.state_mut().selection = vec![id];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    if let Some(d) = h.state_mut().active_family_mut().and_then(|ed| ed.adaptive.as_mut()) {
        d.preview.frames.insert(3, bimcraft_core::adaptive::Frame::at([1200., 900., 1000.]));
    }
    press(&mut h, "Replay Instance");
    let ed = h.state().active_family().unwrap();
    assert!(ed.replaying().is_some());
    let d = ed.adaptive.as_ref().unwrap();
    let document = d.evaluate(&ed.values(), &d.preview);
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

/// The panel made 90 thick in its document: an edit of the family's own.
fn thicken(h: &mut Harness<BimApp>) {
    if let Some(d) = h.state_mut().active_family_mut().and_then(|ed| ed.adaptive.as_mut()) {
        for n in &mut d.nodes {
            if let Operation::Extrude { distance, .. } = &mut n.operation {
                *distance = bimcraft_core::family::Expr::Number(90.);
            }
        }
    }
    h.run();
}

/// Whether [`thicken`]'s edit is in `d`.
fn is_thick(d: &Definition) -> bool {
    let thick = bimcraft_core::family::Expr::Number(90.);
    d.nodes.iter().any(|n| matches!(&n.operation, Operation::Extrude { distance, .. } if *distance == thick))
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
    }
    thicken(&mut h);
    press(&mut h, "Apply to Instance");
    press(&mut h, "Overwrite the existing version");
    let family = h.state().session.model.families["Adaptive panel"].adaptive.as_ref().unwrap();
    assert!(is_thick(family), "the edit is loaded");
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
    assert!(h.query_by_label("Apply to Instance").is_some(), "undone, it replays again");
    press(&mut h, "Apply to Instance");
    assert!(h.query_by_label("Overwrite the existing version").is_none());
    assert_eq!(point_of(&h, second, "p3"), second_at, "the other copy still stands where it stood");
    assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_none() && ed.problem.is_none()));
}

#[test]
fn apply_to_instance_after_points_are_renumbered_in_a_replay_keeps_the_test_placement_on_its_points() {
    // Point 3 numbered 4 while the first copy replays, as Properties' Number does: the two points swap numbers, and the test
    // placement's frame goes with point 3. Applied, the family loads its points renumbered with its own test placement
    // numbered the same way, so the second copy, placed without frames of its own, keeps its shape: point 3 stays at 740 and
    // point 4 where the family has it. The third, placed with frames of its own, keeps them by number: a
    // renumbering is a change of the family's, and its frame 3 now places point 4.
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

#[test]
fn a_point_dragged_while_an_instance_replays_moves_that_instance_alone() {
    // The first copy, placed without frames of its own, replays on the family's test placement, with a frame for each point
    // though the family gives one to point 3 only. Point 1 dragged in the modelling view moves the replay's frame of it, not
    // the family's own, so Apply to Instance loads nothing, the first copy takes point 1 where it was dragged and the second
    // copy keeps it where the family has it.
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

#[test]
fn apply_to_instance_never_reaches_another_instance_that_came_to_have_the_id_of_the_one_replayed() {
    // The copy replayed (point 3 at 1000) is undone in the project, and another placed after it takes its id. It is not the one
    // the document replays: Apply to Instance leaves it its own frames, point 3 at 600.
    let mut h = panel_on_a_test_placement();
    let own = |z: f64| json!({"frames": {"3": {"origin": [1200, 900, z]}}});
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0], "adaptive": own(1000.)}));
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    h.state_mut().selection.clear();
    h.state_mut().session.execute("undo", &json!({})).unwrap();
    let other = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0], "adaptive": own(600.)}));
    assert_eq!(other, first, "the id is handed out again");
    h.run();
    press(&mut h, "Apply to Instance");
    if h.query_by_label("Overwrite the existing version").is_some() {
        press(&mut h, "Overwrite the existing version");
    }
    assert_eq!(point_of(&h, other, "p3"), Some([1200., 900., 600.]), "the other instance keeps its frames");
    assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_none()), "and the replay is over");
}

#[test]
fn replay_instance_never_takes_another_instance_that_came_to_have_the_id_of_the_one_edited() {
    // The copy the document was opened on is undone in the project, and another placed after it takes its id: there is nothing
    // to replay, and the document keeps the family's test placement, point 3 at 740.
    let mut h = panel_on_a_test_placement();
    let own = |z: f64| json!({"frames": {"3": {"origin": [1200, 900, z]}}});
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0], "adaptive": own(1000.)}));
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    h.state_mut().selection.clear();
    h.state_mut().session.execute("undo", &json!({})).unwrap();
    let other = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0], "adaptive": own(600.)}));
    assert_eq!(other, first, "the id is handed out again");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    assert_eq!(shown_at(&h, "p3")[2], 740., "the family's test placement");
    assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_none()));
}

#[test]
fn a_point_without_a_frame_in_the_replay_dragged_there_moves_that_instance_alone() {
    // Reset test placement to definition frames, pressed while the first copy replays, leaves the replay no frame of any point:
    // point 1 dragged then is held in the replay where the family has it and moved there, not in the family, so Apply to
    // Instance loads nothing, the first copy takes point 1 where it was dragged and the second keeps it where it stood.
    let mut h = panel_on_a_test_placement();
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0]}));
    let second = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0]}));
    let family = h.state().session.model.families["Adaptive panel"].clone();
    let second_at = point_of(&h, second, "p1");
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    press(&mut h, "All elements and the test placement");
    press(&mut h, "Simulate placement frames");
    press(&mut h, "Reset test placement to definition frames");
    let frames = |h: &Harness<BimApp>| definition(h).preview.frames.into_keys().collect::<Vec<_>>();
    assert!(frames(&h).is_empty() && h.state().active_family().is_some_and(|ed| ed.replaying().is_some()));
    let from = shown_at(&h, "p1");
    drag_model(&mut h, from, vec2(80., 0.));
    let to = shown_at(&h, "p1");
    assert!((0..3).any(|k| (to[k] - from[k]).abs() > 1.), "the drag moves point 1: {from:?} to {to:?}");
    assert_eq!(frames(&h), [1], "held in the replay, the point dragged alone");
    press(&mut h, "Create");
    press(&mut h, "Apply to Instance");
    assert!(h.query_by_label("Overwrite the existing version").is_none(), "nothing of the family changed, nothing asked");
    assert_eq!(h.state().session.model.families["Adaptive panel"], family, "the family is as it was");
    assert_eq!(point_of(&h, second, "p1"), second_at, "the other copy keeps point 1 where it stood");
    assert_eq!(point_of(&h, first, "p1"), Some(to), "the copy replayed takes it where it was dragged");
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

/// A window where the first of two copies, with frames of its own (point 3 at 1000), replays in the family's document, the panel
/// made 90 thick there; the second stands on the family's test placement, point 3 at 740. The two copies.
fn an_edited_replay() -> (Harness<'static, BimApp>, bimcraft_core::model::Id, bimcraft_core::model::Id) {
    let mut h = panel_on_a_test_placement();
    let own = json!({"frames": {"3": {"origin": [1200, 900, 1000]}}});
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0], "adaptive": own}));
    let second = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0]}));
    h.state_mut().selection = vec![first];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    thicken(&mut h);
    (h, first, second)
}

/// The test placement's frame of point 3 in the project's family `name`.
fn test_frame(h: &Harness<BimApp>, name: &str) -> Option<[f64; 3]> {
    h.state().session.model.families[name].adaptive.as_ref().and_then(|d| d.preview.frames.get(&3)).map(|f| f.origin)
}

/// The adaptive copies of the project but `known`.
fn placed_since(h: &Harness<BimApp>, known: &[bimcraft_core::model::Id]) -> Vec<bimcraft_core::model::Id> {
    let components = h.state().session.model.elements.iter().filter(|(_, e)| matches!(e, Element::Component(_)));
    components.map(|(id, _)| *id).filter(|id| !known.contains(id)).collect()
}

#[test]
fn load_into_project_while_an_instance_replays_moves_no_copy() {
    // Load into Project, and Load into Project and Close, load the edit with the family's own test placement, not the one
    // replayed: the second copy, on it, stays at 740. The document left open still shows the replay.
    for button in ["Load into Project", "Load into Project and Close"] {
        let (mut h, first, second) = an_edited_replay();
        press(&mut h, button);
        press(&mut h, "Overwrite the existing version");
        assert!(is_thick(h.state().session.model.families["Adaptive panel"].adaptive.as_ref().unwrap()), "{button}: the edit is loaded");
        assert_eq!(point_of(&h, second, "p3"), Some([1200., 900., 740.]), "{button}: the other copy stays where it stood");
        assert_eq!(test_frame(&h, "Adaptive panel"), Some([1200., 900., 740.]), "{button}: the family keeps its test placement");
        assert_eq!(point_of(&h, first, "p3"), Some([1200., 900., 1000.]), "{button}: the copy replayed keeps its frames");
        if button == "Load into Project" {
            assert_eq!(shown_at(&h, "p3")[2], 1000., "the document still shows the replay");
            assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_some() && !ed.unsaved()));
        }
    }
}

#[test]
fn place_instance_while_an_instance_replays_places_what_is_shown_and_moves_no_copy() {
    // The new copy stands as the replay shows it, point 3 at 1000; the family loads with its own test placement, so the second
    // copy stays at 740. So it does with the copy replayed deleted in the project meanwhile.
    for deleted in [false, true] {
        let (mut h, first, second) = an_edited_replay();
        if deleted {
            h.state_mut().selection.clear();
            h.state_mut().session.execute("delete", &json!({"ids": [first]})).unwrap();
            h.run();
        }
        let shown = ["p1", "p2", "p3", "p4"].map(|p| Some(shown_at(&h, p)));
        assert_eq!(shown[2].map(|p| p[2]), Some(1000.));
        press(&mut h, "Place Instance");
        press(&mut h, "Overwrite the existing version");
        assert_eq!(point_of(&h, second, "p3"), Some([1200., 900., 740.]), "the other copy stays where it stood (deleted: {deleted})");
        assert_eq!(test_frame(&h, "Adaptive panel"), Some([1200., 900., 740.]), "the family keeps its test placement");
        let new = placed_since(&h, &[first, second]);
        assert_eq!(new.len(), 1, "one copy placed");
        assert_eq!(["p1", "p2", "p3", "p4"].map(|p| point_of(&h, new[0], p)), shown, "where the document shows it (deleted: {deleted})");
    }
}

#[test]
fn a_family_saved_while_an_instance_replays_keeps_its_own_test_placement() {
    // Saved to a file (asked for, then in place) and to the Favorites, the family has its own test placement, point 3 at 740,
    // with the edit; the document still shows the replay.
    let dir = tempfile::tempdir().unwrap();
    let (mut h, ..) = an_edited_replay();
    let path = dir.path().join("Adaptive panel.bimf");
    let frame = |d: Option<&Definition>| d.filter(|d| is_thick(d)).and_then(|d| d.preview.frames.get(&3)).map(|f| f.origin);
    let own = Some([1200., 900., 740.]);
    h.state_mut().family_save(true);
    h.run();
    let tx = crate::dialog::BEGUN.with(|b| b.borrow_mut().pop()).expect("a dialog was begun");
    tx.send(Some(vec![path.clone()])).unwrap();
    h.run();
    assert_eq!(frame(crate::editor::read_family_file(&path).unwrap().1.adaptive.as_ref()), own, "saved as");
    std::fs::remove_file(&path).unwrap();
    h.state_mut().family_save(false);
    h.run();
    assert_eq!(frame(crate::editor::read_family_file(&path).unwrap().1.adaptive.as_ref()), own, "saved in place");
    let favorites = dir.path().join("favorites.json");
    h.state_mut().favorites_path = Some(favorites.clone());
    press(&mut h, "Insert");
    press(&mut h, "Add to Favorites");
    let kept = bimcraft_core::favorites::Favorites::read(&favorites).unwrap();
    assert_eq!(frame(kept.families["Adaptive panel"].family.adaptive.as_ref()), own, "added to the Favorites");
    assert_eq!(shown_at(&h, "p3")[2], 1000., "the document still shows the replay");
    assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_some()));
}

#[test]
fn a_family_the_project_no_longer_has_loads_from_a_replay_with_the_test_placement_its_document_had() {
    // The project's family renamed while its document replays the first copy: it loads as a new family, which takes the test
    // placement the document had before the replay, point 3 at 740, not the first copy's frames.
    let (mut h, first, second) = an_edited_replay();
    h.state_mut().session.execute("family", &json!({"name": "Adaptive panel", "rename": "Renamed"})).unwrap();
    h.run();
    press(&mut h, "Load into Project");
    assert_eq!(test_frame(&h, "Adaptive panel"), Some([1200., 900., 740.]), "the test placement the document had");
    assert_eq!(shown_at(&h, "p3")[2], 1000., "the document still shows the replay");
    assert_eq!(point_of(&h, first, "p3"), Some([1200., 900., 1000.]));
    assert_eq!(point_of(&h, second, "p3"), Some([1200., 900., 740.]));
}

/// Point 3 of the instance replayed raised to `z` in its document: a frame of that instance's, not the family's.
fn raise(h: &mut Harness<BimApp>, z: f64) {
    if let Some(d) = h.state_mut().active_family_mut().and_then(|ed| ed.adaptive.as_mut()) {
        d.preview.frames.insert(3, bimcraft_core::adaptive::Frame::at([1200., 900., z]));
    }
    h.run();
}

/// Whether the document in front has unsaved changes.
fn unsaved(h: &Harness<BimApp>) -> bool {
    h.state().active_family().expect("a family document").unsaved()
}

/// A window where the panel's document replays a copy placed without frames of its own, on the family's test placement (point 3
/// at 740). The copy.
fn a_replay() -> (Harness<'static, BimApp>, bimcraft_core::model::Id) {
    let mut h = panel_on_a_test_placement();
    let id = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0]}));
    h.state_mut().selection = vec![id];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    (h, id)
}

#[test]
fn what_is_moved_in_a_replay_stays_unsaved_until_apply_to_instance_gives_it() {
    // Point 3 raised to 1000 in the replay is the instance's: Load into Project loads nothing of it (the family is as it was),
    // so the document still has it unsaved, and Load into Project and Close, chosen in the question closing asks too, leaves
    // it open and says what saves it. Applied, nothing is unsaved and it closes.
    let (mut h, id) = a_replay();
    assert!(!unsaved(&h), "a replay is no change");
    raise(&mut h, 1000.);
    assert!(unsaved(&h));
    press(&mut h, "Load into Project");
    assert!(h.query_by_label("Overwrite the existing version").is_none(), "nothing of the family changed");
    assert!(unsaved(&h), "loading the family saves nothing of the instance's");
    let says = "Apply to Instance: the instance the family was opened on takes the test placement";
    assert!(h.query_by_label(says).is_none());
    press(&mut h, "Load into Project and Close");
    assert!(h.state().active_family().is_some(), "still open: what was moved would be lost");
    assert!(h.query_by_label(says).is_some(), "and it says what saves it");
    let doc = h.state().active_doc().unwrap();
    h.state_mut().ask_close_family(doc, crate::editor::tabs::Then::Nothing);
    h.run();
    let ask = h.get_by_label("Save changes to Adaptive panel?").rect().center().y;
    let buttons: Vec<egui::Pos2> = h.get_all_by_label("Load into Project and Close").map(|n| n.rect().center()).collect();
    let button = buttons.into_iter().find(|p| p.y > ask).expect("the question's");
    click_at(&mut h, button);
    h.run();
    assert_eq!(h.state().active_doc(), Some(doc), "the question's Load into Project and Close neither");
    assert_eq!(shown_at(&h, "p3")[2], 1000.);
    press(&mut h, "Create");
    press(&mut h, "Apply to Instance");
    assert_eq!(point_of(&h, id, "p3"), Some([1200., 900., 1000.]), "the instance takes it");
    assert!(!unsaved(&h));
    press(&mut h, "Load into Project and Close");
    assert!(h.state().active_family().is_none(), "nothing left to save: it closes");
}

#[test]
fn a_family_saved_in_a_replay_leaves_what_was_moved_there_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = a_replay();
    raise(&mut h, 1000.);
    h.state_mut().favorites_path = Some(dir.path().join("favorites.json"));
    press(&mut h, "Insert");
    press(&mut h, "Add to Favorites");
    assert!(unsaved(&h), "the Favorites keep the family, not where the instance's point is");
}

#[test]
fn replay_instance_again_and_undo_past_a_replay_loaded_leave_nothing_unsaved() {
    // Replay Instance pressed again puts the instance back as the project has it, and undone past a replay loaded as it was the
    // document is as it was opened: the project has both.
    let (mut h, _) = a_replay();
    raise(&mut h, 1000.);
    press(&mut h, "Replay Instance");
    assert_eq!(shown_at(&h, "p3")[2], 740.);
    assert!(!unsaved(&h), "replayed again");
    press(&mut h, "Load into Project");
    for _ in 0..3 {
        h.state_mut().family_undo();
        h.run();
        h.run();
    }
    assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_none()), "undone past the replay");
    assert!(!unsaved(&h), "as it was opened");
}

#[test]
fn a_test_placement_changed_before_a_replay_is_the_one_loaded() {
    // The family's test placement edited in the document (point 3 to 600) before the copy is replayed is an edit of the family's
    // as any other: Load into Project asks, and loads it.
    let mut h = panel_on_a_test_placement();
    let own = json!({"frames": {"3": {"origin": [1200, 900, 1000]}}});
    let id = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0], "adaptive": own}));
    h.state_mut().selection = vec![id];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    raise(&mut h, 600.);
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    assert_eq!(shown_at(&h, "p3")[2], 1000.);
    assert!(unsaved(&h), "the edit made before the replay");
    press(&mut h, "Load into Project");
    press(&mut h, "Overwrite the existing version");
    assert_eq!(test_frame(&h, "Adaptive panel"), Some([1200., 900., 600.]));
    assert_eq!(point_of(&h, id, "p3"), Some([1200., 900., 1000.]), "the copy replayed keeps its frames");
    assert!(!unsaved(&h));
}

/// `text` typed in Properties' Position, in the `n`th of its three fields.
fn type_position(h: &mut Harness<BimApp>, n: usize, text: &str) {
    h.get_by_label("Position").scroll_to_me();
    h.run();
    let label = h.get_by_label("Position").rect();
    let mut fields: Vec<_> = h
        .get_all_by_role(Role::SpinButton)
        .filter(|f| (f.rect().center().y - label.center().y).abs() < 6. && f.rect().left() >= label.right())
        .collect();
    fields.sort_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    fields[n].focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(Event::Text(text.into()));
    h.run();
    key(h, Key::Enter);
}

#[test]
fn a_position_typed_while_an_instance_replays_moves_that_instance_alone() {
    // Position in Properties, of a placement point and of a shape handle, is where the instance replayed has it, and what is
    // typed there moves that instance's frame as a drag does: the family is as it was, and so is the other copy.
    for (mut h, point) in [(panel_on_a_test_placement(), "p1"), (panel_with_a_handle(), "h")] {
        let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0]}));
        let second = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0]}));
        let family = h.state().session.model.families["Adaptive panel"].clone();
        let second_at = point_of(&h, second, point);
        h.state_mut().selection = vec![first];
        h.state_mut().edit_family("Adaptive panel");
        h.run();
        press(&mut h, "Create");
        press(&mut h, "Replay Instance");
        if let Some(ed) = h.state_mut().active_family_mut() {
            ed.modeller.selection = vec![point.into()];
        }
        h.run();
        let from = shown_at(&h, point);
        type_position(&mut h, 0, "350");
        assert_eq!(shown_at(&h, point), [350., from[1], from[2]], "{point}: it moves on screen");
        press(&mut h, "Create");
        press(&mut h, "Apply to Instance");
        assert!(h.query_by_label("Overwrite the existing version").is_none(), "{point}: nothing of the family changed");
        assert_eq!(h.state().session.model.families["Adaptive panel"], family, "{point}");
        assert_eq!(point_of(&h, second, point), second_at, "{point}: the other copy stays where it stood");
        assert_eq!(point_of(&h, first, point), Some([350., from[1], from[2]]), "{point}: the copy replayed takes it");
    }
}

#[test]
fn a_replay_ended_with_its_instance_gone_leaves_none_of_its_parameters() {
    // The panel as thick as an instance parameter, 60 in the family and 99 in the copy: replayed, deleted in the project and
    // loaded, the document no longer shows the copy's 99.
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    let thickness = json!([{"name": "Thickness", "kind": "length", "value": 60, "instance": true}]);
    let panel = bimcraft_core::adaptive::four_point_panel();
    let family = json!({"name": "Adaptive panel", "parameters": thickness, "types": {"A": {}}, "adaptive": panel});
    h.state_mut().session.execute("family", &family).unwrap();
    let id = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0], "params": {"Thickness": 99}}));
    h.state_mut().selection = vec![id];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    let shows = |h: &Harness<BimApp>| format!("{:?}", h.state().active_family().unwrap().values().get("Thickness"));
    let own = shows(&h);
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    assert_ne!(shows(&h), own, "the copy's");
    h.state_mut().selection.clear();
    h.state_mut().session.execute("delete", &json!({"ids": [id]})).unwrap();
    h.run();
    press(&mut h, "Load into Project");
    assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_none()));
    assert_eq!(shows(&h), own, "the family's again");
}

#[test]
fn edit_family_on_another_instance_of_an_open_family_is_the_one_replay_instance_takes() {
    let mut h = panel_on_a_test_placement();
    let own = |z: f64| json!({"frames": {"3": {"origin": [1200, 900, z]}}});
    let first = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0], "adaptive": own(1000.)}));
    let second = placed(&mut h, json!({"family": "Adaptive panel", "at": [5000, 0], "adaptive": own(600.)}));
    for (id, z) in [(first, 1000.), (second, 600.)] {
        h.state_mut().selection = vec![id];
        h.state_mut().edit_family("Adaptive panel");
        h.run();
        press(&mut h, "Create");
        press(&mut h, "Replay Instance");
        assert_eq!(shown_at(&h, "p3")[2], z);
    }
    assert_eq!(h.state().families.len(), 1, "one document");
    assert!(!unsaved(&h));
}

/// `button` of the family document in front pressed, and the open project `seq` picked to load it into.
fn load_into(h: &mut Harness<BimApp>, button: &str, seq: u64) {
    press(h, button);
    let ask = h.get_by_label("Load Adaptive panel into which project?").rect().center().y;
    let name = h.state().open_project_list().into_iter().find(|p| p.0 == seq).unwrap().2;
    let rows: Vec<egui::Pos2> = h.get_all_by_label(&name).map(|n| n.rect().center()).collect();
    let row = rows.into_iter().find(|p| p.y > ask).expect("the project's button");
    click_at(h, row);
    h.run();
}

#[test]
fn a_replay_ends_at_the_next_load_once_its_project_is_closed() {
    // The project of the copy replayed closed, its family document stays: there is no instance to give the placement to, so
    // loading ends the replay, and Load into Project and Close closes.
    let (mut h, _) = a_replay();
    raise(&mut h, 1000.);
    let seq = h.state().project_seq;
    let ctx = h.ctx.clone();
    h.state_mut().close_project_uid(seq, &ctx);
    h.run();
    assert_ne!(h.state().project_seq, seq);
    let doc = h.state().families[0].id;
    h.state_mut().activate_doc(doc);
    h.run();
    press(&mut h, "Load into Project and Close");
    assert!(h.state().families.is_empty(), "loaded and closed");
    assert_eq!(test_frame(&h, "Adaptive panel"), Some([1200., 900., 740.]), "with the family's own test placement");
}

#[test]
fn a_replay_goes_on_once_its_project_is_opened_again() {
    // The project of the copy replayed closed and opened again is a new tab with the same instance: a load into another open
    // project leaves the replay on, with what was moved in it.
    let dir = tempfile::tempdir().unwrap();
    let (home, beta) = (dir.path().join("Home.bimc"), dir.path().join("Beta.bimc"));
    Session::new().execute("save", &json!({"path": beta})).unwrap();
    let (mut h, id) = a_replay();
    h.state_mut().session.execute("save", &json!({"path": home})).unwrap();
    raise(&mut h, 1000.);
    let (seq, doc) = (h.state().project_seq, h.state().families[0].id);
    let ctx = h.ctx.clone();
    h.state_mut().close_project_uid(seq, &ctx);
    h.run();
    assert!(h.state_mut().open_path(&home));
    h.run();
    let home = h.state().project_seq;
    assert_ne!(home, seq, "a tab of its own");
    assert!(h.state_mut().open_path(&beta));
    h.run();
    let beta = h.state().project_seq;
    h.state_mut().activate_doc(doc);
    h.run();
    load_into(&mut h, "Load into Project and Close", beta);
    assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_some()) && unsaved(&h), "still open with what was moved");
    press(&mut h, "Create");
    load_into(&mut h, "Apply to Instance", home);
    assert_eq!(point_of(&h, id, "p3"), Some([1200., 900., 1000.]), "the instance takes it");
}

#[test]
fn what_a_load_was_refused_for_stays_said_when_it_ended_the_replay_too() {
    let (mut h, id) = a_replay();
    h.state_mut().selection.clear();
    h.state_mut().session.execute("delete", &json!({"ids": [id]})).unwrap();
    // A name of a space is none: a field takes no empty text typed.
    type_into(&mut h, "Family name", " ");
    press(&mut h, "Load into Project");
    h.run();
    h.run();
    let ed = h.state().active_family().unwrap();
    assert!(ed.replaying().is_none(), "the instance is gone");
    assert_eq!(ed.problem(), Some("a family needs a name"));
    h.state_mut().family_undo();
    h.run();
    h.run();
    assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_some()), "and undo has the replay back");
}

#[test]
fn a_handle_deleted_in_a_replay_is_the_familys_change_and_no_move_of_the_instance() {
    let mut h = panel_with_a_handle();
    let own = json!({"handles": {"h": {"origin": [600, -900, 0]}}});
    let id = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0], "adaptive": own}));
    h.state_mut().selection = vec![id];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    press(&mut h, "Create");
    press(&mut h, "Replay Instance");
    assert_eq!(shown_at(&h, "h"), [600., -900., 0.]);
    if let Some(d) = h.state_mut().active_family_mut().and_then(|ed| ed.adaptive.as_mut()) {
        d.remove(&["h".to_string()]);
    }
    h.run();
    assert!(unsaved(&h));
    press(&mut h, "Load into Project");
    press(&mut h, "Overwrite the existing version");
    assert!(!unsaved(&h), "the family is loaded, and nothing of the instance's was moved");
}

#[test]
fn a_family_loaded_into_another_open_project_still_replays_its_instance() {
    // The copy replayed is in the first project, which is still open: the family loaded into the second, the document goes on
    // replaying it, with what was moved there, and back in the first Apply to Instance gives it.
    let dir = tempfile::tempdir().unwrap();
    let beta = dir.path().join("Beta.bimc");
    Session::new().execute("save", &json!({"path": beta})).unwrap();
    let (mut h, id) = a_replay();
    let home = h.state().project_seq;
    raise(&mut h, 1000.);
    let doc = h.state().sheet;
    assert!(h.state_mut().open_path(&beta));
    h.run();
    h.state_mut().open_sheet(doc);
    h.run();
    let beta = h.state().open_project_list().into_iter().map(|p| p.0).find(|seq| *seq != home).unwrap();
    load_into(&mut h, "Load into Project", beta);
    assert_eq!(h.state().project_seq, beta);
    assert_eq!(test_frame(&h, "Adaptive panel"), Some([1200., 900., 740.]), "the other project takes the family's own");
    assert_eq!(shown_at(&h, "p3")[2], 1000., "the document still shows the replay");
    assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_some()) && unsaved(&h));
    // Edit Family there on an instance of its own makes that the next replayed, and leaves this replay the first project's.
    let other = placed(&mut h, json!({"family": "Adaptive panel", "at": [0, 0]}));
    h.state_mut().selection = vec![other];
    h.state_mut().edit_family("Adaptive panel");
    h.run();
    load_into(&mut h, "Load into Project and Close", beta);
    assert!(h.state().active_family().is_some_and(|ed| ed.replaying().is_some()) && unsaved(&h), "still open with what was moved");
    press(&mut h, "Create");
    load_into(&mut h, "Apply to Instance", home);
    assert_eq!(h.state().project_seq, home);
    assert_eq!(point_of(&h, id, "p3"), Some([1200., 900., 1000.]), "back in its project, the instance takes it");
    assert!(!unsaved(&h));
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
fn the_view_house_looks_from_the_side_clicked_and_home_goes_home_as_in_revit() {
    let mut h = modelling();
    let (cam, rect) = {
        let m = &h.state().active_family().unwrap().modeller;
        (m.camera.expect("a camera"), m.rect)
    };
    let house = crate::view_house::rect(rect, crate::view_house::corner(rect)).expect("the view house shows");
    let front = crate::view_house::zone_points(&cam, house, [0, -1, 0]);
    click_at(&mut h, front[0]);
    let now = h.state().active_family().unwrap().modeller.camera.unwrap();
    assert_eq!((now.azimuth, now.elevation), (-90., 0.), "seen from the front");
    click_at(&mut h, crate::view_house::home_rect(house).center());
    let home = h.state().active_family().unwrap().modeller.camera.unwrap();
    assert_eq!((home.azimuth, home.elevation), (bimcraft_core::view3d::AZIMUTH, bimcraft_core::view3d::ELEVATION), "home again");
    assert!(definition(&h).nodes.is_empty(), "the house's clicks select and place nothing");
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
    let at = crate::view_house::rect(m.rect, crate::view_house::corner(m.rect)).expect("the view house shows").center();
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
    let cube = crate::view_house::rect(m.rect, crate::view_house::corner(m.rect)).expect("the view house shows").center();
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
