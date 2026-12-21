//! The Survey Area Properties palette's Part breakdown and explicit cut action.

use super::*;
use crate::tests::parts::part_of;

const OUTLINE: [[u32; 2]; 4] = [[1000, 500], [2000, 500], [2000, 1500], [1000, 1500]];

fn panel(arc: Option<u32>) -> (Harness<'static, BimApp>, Id, Id) {
    let mut session = Session::new();
    session
        .execute(
            "type",
            &json!({"category": "wall", "name": "Historic", "layers": [
                {"function": "finish", "thickness": 20, "material": "Plaster"},
                {"function": "structure", "thickness": 460, "material": "Brick"}
            ]}),
        )
        .unwrap();
    let mut wall = json!({"points": [[0, 0], [6000, 0]], "height": 3000, "type": "Historic"});
    if let Some(arc) = arc {
        wall["arc"] = json!(arc);
    }
    let host = session.execute("wall", &wall).unwrap()["ids"][0].as_u64().unwrap();
    let area =
        session.execute("survey_area", &json!({"host": host, "face": "exterior", "outline": OUTLINE})).unwrap()["id"].as_u64().unwrap();
    let mut app = BimApp::new(session);
    app.selection = vec![area];
    let h = Harness::builder().with_size([420.0, 960.0]).build_ui_state(|ui, app: &mut BimApp| app.properties(ui), app);
    (h, host, area)
}

fn create_parts(h: &mut Harness<BimApp>, host: Id) -> [Id; 2] {
    h.state_mut().session.execute("create_parts", &json!({"id": host})).unwrap();
    h.run();
    h.state().session.model.parts_of(host).try_into().unwrap()
}

fn volume(h: &Harness<BimApp>, id: Id) -> f64 {
    h.state().session.model.part_quantities(&part_of(h, id)).unwrap().1
}

#[test]
fn survey_part_breakdown_updates_with_depth_and_is_hidden_for_drawn_items() {
    let (mut h, host, area) = panel(None);
    assert!(h.query_by_label("Part Breakdown").is_none());
    let [finish, structure] = create_parts(&mut h, host);
    h.get_by_label("Part Breakdown");
    h.get_by_role_and_label(Role::Link, &format!("Part {finish}"));
    assert!(h.query_by_label(&format!("Part {structure}")).is_none());
    h.get_by_label("Uncovered Area");
    assert!(h.query_by_label("Estimated Volume 0.010 m³").is_none());

    h.state_mut().session.execute("survey_area", &json!({"id": area, "depth": 10})).unwrap();
    h.run();
    h.get_by_label("Estimated Volume 0.010 m³");
    h.state_mut().session.execute("survey_area", &json!({"id": area, "item": "Stone"})).unwrap();
    h.run();
    assert!(h.query_by_label("Part Breakdown").is_none());
    assert!(h.query_by_label("Cut Part").is_none());
}

#[test]
fn survey_part_cut_changes_only_the_chosen_part_and_undoes_in_one_step() {
    let (mut h, host, area) = panel(None);
    let [finish, structure] = create_parts(&mut h, host);
    let before = Arc::clone(&h.state().session.model);
    let history = h.state().session.history().len();
    let original_finish = volume(&h, finish);
    let original_structure = volume(&h, structure);
    let button = h.get_by_role_and_label(Role::Button, "Cut Part");
    assert!(!button.accesskit_node().is_disabled());
    button.click();
    h.run();

    let session = &h.state().session;
    assert!(!h.state().status.error, "{}", h.state().status.text);
    assert_eq!(session.history().len(), history + 1);
    let children = session.model.part_divisions(finish);
    assert_eq!(children.len(), 2);
    let child_volumes: Vec<_> = children.iter().map(|id| volume(&h, *id)).collect();
    assert!(child_volumes.iter().any(|v| (v - 20_000_000.0).abs() < 1.0));
    assert!((child_volumes.iter().sum::<f64>() - original_finish).abs() < 1.0);
    assert_eq!(volume(&h, structure), original_structure);
    assert_eq!(session.model.elements.get(host), before.elements.get(host));
    assert_eq!(session.model.elements.get(area), before.elements.get(area));

    h.state_mut().session.execute("undo", &json!({})).unwrap();
    h.run();
    assert!(h.state().session.model.part_divisions(finish).is_empty());
    assert_eq!(volume(&h, finish), original_finish);
    assert!(!h.get_by_role_and_label(Role::Button, "Cut Part").accesskit_node().is_disabled());
}

#[test]
fn a_rejected_depth_edit_does_not_cut_the_survey_part() {
    for (surrender, typed, error) in [
        (egui::SurrenderFocusOn::Clicks, "not a length", "Enter a length in the project's units."),
        (egui::SurrenderFocusOn::Presses, "-1 mm", "its depth is a length over 0 mm"),
    ] {
        let (mut h, host, area) = panel(None);
        let [finish, _] = create_parts(&mut h, host);
        h.ctx.options_mut(|options| options.input_options.surrender_focus_on = surrender);
        let before = Arc::clone(&h.state().session.model);
        let history = h.state().session.history().len();
        type_into(&mut h, "Depth", typed);
        assert_eq!(text_field(&h, "Depth").accesskit_node().value().as_deref(), Some(typed));

        let cut = h.get_by_role_and_label(Role::Button, "Cut Part").rect().center();
        h.hover_at(cut);
        h.run();
        h.event(button(cut, true));
        h.step();
        h.event(button(cut, false));
        h.run();

        let session = &h.state().session;
        assert!(session.model.part_divisions(finish).is_empty(), "{surrender:?}");
        assert_eq!(session.history().len(), history);
        assert_eq!(session.model.elements.get(area), before.elements.get(area));
        assert!(h.state().status.error && h.state().status.text.contains(error), "{:?}", h.state().status);
    }
}

#[test]
fn an_accessibility_cut_waits_for_the_focused_depth_draft() {
    let (mut h, host, _) = panel(None);
    let [finish, _] = create_parts(&mut h, host);
    let history = h.state().session.history().len();
    type_into(&mut h, "Depth", "not a length");
    h.get_by_role_and_label(Role::Button, "Cut Part").click_accesskit();
    h.run();
    assert!(text_field(&h, "Depth").is_focused());
    assert!(h.state().session.model.part_divisions(finish).is_empty());
    assert_eq!(h.state().session.history().len(), history);
    assert_eq!(h.state().status.text, "Finish editing Depth before cutting a Part.");

    h.key_press(Key::Escape);
    h.run();
    h.get_by_role_and_label(Role::Button, "Cut Part").click();
    h.run();
    assert_eq!(h.state().session.history().len(), history + 1);
    assert_eq!(h.state().session.model.part_divisions(finish).len(), 2);
}

#[test]
fn survey_part_cut_is_disabled_for_a_patch_with_a_hole() {
    let (mut h, host, area) = panel(None);
    create_parts(&mut h, host);
    h.state_mut()
        .session
        .execute("survey_area", &json!({"id": area, "holes": [[[1200, 700], [1600, 700], [1600, 1000], [1200, 1000]]]}))
        .unwrap();
    h.run();
    assert!(h.get_by_role_and_label(Role::Button, "Cut Part").accesskit_node().is_disabled());
    assert!(h.get_all_by_label("0.88 m²").count() > 0);
}

#[test]
fn survey_part_breakdown_explains_unsupported_curved_faces() {
    let (mut h, host, _) = panel(Some(90));
    create_parts(&mut h, host);
    h.get_by_label("Part breakdown is unavailable for this survey area.");
    assert!(h.query_by_label("Cut Part").is_none());
}

#[test]
fn the_part_breakdown_follows_the_project_units_even_for_a_small_patch() {
    let (mut h, host, area) = panel(None);
    create_parts(&mut h, host);
    h.state_mut().session.execute("survey_area", &json!({"id": area, "depth": 0.1})).unwrap();
    h.run();
    h.get_by_label("Estimated Volume <0.001 m³");
    h.state_mut().session.execute("units", &json!({"length": "ft"})).unwrap();
    h.run();
    h.get_by_label("Estimated Volume 0.004 ft³");
    assert!(h.get_all_by_label("10.76 ft²").count() >= 3);
    assert!(h.get_all_by_label("0.00 ft²").count() >= 2);
}

/// Set BIMCRAFT_SURVEY_PARTS_DUMP to inspect the actual Properties palette in each window theme.
#[test]
fn survey_part_screenshots() {
    let Ok(folder) = std::env::var("BIMCRAFT_SURVEY_PARTS_DUMP") else { return };
    std::fs::create_dir_all(&folder).unwrap();
    let script = r#"type {"category":"floor","name":"Stone paving","layers":[{"function":"finish","thickness":40},{"function":"structure","thickness":160}]}
floor {"type":"Stone paving","boundary":[[0,0],[6000,0],[6000,4000],[0,4000]]}
create_parts {"id":100002}
survey_area {"host":100002,"face":"top","outline":[[1200,900],[3200,900],[3200,1600],[2500,1600],[2500,2400],[1200,2400]],"depth":5,"condition":"crust","severity":3,"description":"Stone paving","intervention":"Cleaning"}"#;
    for (name, dark, light_canvas) in [("light", false, false), ("dark", true, false), ("dark-ui-light-canvas", true, true)] {
        let mut h = app(script);
        h.ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
        h.state_mut().light_canvas = light_canvas;
        let docking = &mut h.state_mut().docking;
        docking.right.push(docking.left.pop().unwrap());
        h.set_size(vec2(1600., 1120.));
        h.run();
        h.state_mut().fit();
        h.state_mut().selection = vec![100005];
        h.run();
        h.get_by_label("Part Breakdown");
        h.render().unwrap().save(std::path::Path::new(&folder).join(format!("survey-parts-{name}.png"))).unwrap();
    }
}
