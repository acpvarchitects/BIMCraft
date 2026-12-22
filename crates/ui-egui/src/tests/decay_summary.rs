//! The Decay Summary starter and the survey colour fill named for it.

use super::*;
use bimcraft_core::graphics::graphics_of;
use bimcraft_core::schedule;

const SURVEYED: &str = r#"type {"category":"floor","name":"Stone paving","layers":[{"function":"finish","thickness":40},{"function":"structure","thickness":160}]}
floor {"type":"Stone paving","boundary":[[0,0],[6000,0],[6000,4000],[0,4000]]}
create_parts {"id":100002}
survey_area {"host":100002,"face":"top","outline":[[500,500],[1500,500],[1500,1500],[500,1500]],"depth":10,"condition":"crust","severity":3}
survey_area {"host":100002,"face":"top","outline":[[2000,500],[3500,500],[3500,1500],[2000,1500]],"depth":20,"condition":"crust","severity":3}
survey_area {"host":100002,"face":"top","outline":[[4000,500],[4750,500],[4750,1500],[4000,1500]],"depth":8,"condition":"efflorescence","severity":2}
survey_area {"host":100002,"face":"top","outline":[[500,2000],[1500,2000],[1500,3000],[500,3000]],"depth":10}"#;

fn open_decay_summary(h: &mut Harness<BimApp>) -> Id {
    press(h, "View");
    press(h, "Schedules");
    press(h, "Decay Summary");
    let Sheet::Table(id) = h.state().sheet else { panic!("Decay Summary did not open") };
    id
}

#[test]
fn decay_summary_starter_counts_each_classified_area_once_on_a_floor_with_parts() {
    assert!(schedule::STARTERS.contains(&"decay-summary"));
    let mut h = app_at(SURVEYED, 0.05);
    let [crust_a, crust_b, efflorescence, _unclassified]: [Id; 4] = ids(&h, "surveyarea").try_into().unwrap();
    assert_eq!(ids(&h, "part").len(), 2);
    let id = open_decay_summary(&mut h);
    let m = &h.state().session.model;
    let Some(Element::Schedule(sc)) = m.elements.get(id) else { panic!("the starter schedule was not saved") };
    assert_eq!((sc.name.as_str(), sc.of.as_str(), sc.grouped), ("Decay Summary", "surveydecay", true));
    let fields = ["Condition", "Severity", "Area", "Estimated Volume", "Count"];
    assert_eq!(sc.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), fields);
    for label in fields.into_iter().chain(["Crust", "Efflorescence", "2.50 m²", "0.040 m³", "0.75 m²", "0.006 m³"]) {
        h.get_by_label(label);
    }
    let table = schedule::table_kept(m, Some(id), sc).unwrap();
    assert_eq!(table.rows.len(), 2);
    for (condition, severity, count, source_areas) in
        [("Crust", 3.0, 2.0, vec![crust_a, crust_b]), ("Efflorescence", 2.0, 1.0, vec![efflorescence])]
    {
        let row = table.rows.iter().position(|row| row[0] == condition).unwrap();
        assert_eq!((table.rows[row][1].as_f64(), table.rows[row][4].as_f64()), (Some(severity), Some(count)));
        assert_eq!(table.ids[row], source_areas);
    }
    h.get_by_label("Total");
    h.get_by_label("3.25 m²");
    h.get_by_label("0.046 m³");
}

#[test]
fn decay_summary_explains_why_a_curved_survey_area_was_skipped_when_empty() {
    let mut h = app_at(
        r#"wall {"points":[[0,0],[4000,0]],"height":3000,"arc":90}
create_parts {"id":100002}
survey_area {"host":100002,"face":"exterior","outline":[[1000,500],[2000,500],[2000,1500],[1000,1500]],"condition":"crust","depth":10}"#,
        0.05,
    );
    let area = ids(&h, "surveyarea")[0];
    open_decay_summary(&mut h);
    h.get_by_label("No rows yet: the decay summary is empty.");
    h.get_by_label_contains(&format!("Survey area {area} was skipped."));
    h.get_by_label_contains("curved or changes slope");
}

#[test]
fn decay_summary_is_a_new_schedule_category() {
    let mut h = app_at("", 0.05);
    press(&mut h, "View");
    press(&mut h, "Schedules");
    press(&mut h, "Schedule/Quantities…");
    h.get_by_role_and_label(Role::Button, "Decay Summaries").click_accesskit();
    h.run();
    assert_eq!(field_text(&h, "Name:"), "Decay Summary Schedule");
    press(&mut h, "OK");
    let (_, sc) = h.state().shown_schedule().unwrap();
    assert_eq!(sc.category(), "surveydecay");
}

#[test]
fn decay_summary_is_absent_from_view_filter_categories() {
    let mut h = app(BOX);
    shortcut(&mut h, "FT");
    press(&mut h, "New");
    for label in ["Walls", "Survey Areas", "Parts"] {
        h.get_by_role_and_label(Role::CheckBox, label);
    }
    assert!(h.query_by_role_and_label(Role::CheckBox, "Decay Summaries").is_none());
}

#[test]
fn decay_summary_can_be_chosen_for_a_views_survey_colour_fill() {
    let mut h = wide(SURVEYED);
    h.set_size(vec2(1600.0, 1000.0));
    h.run();
    choose(&mut h, "Colour Fill", "Decay Summary (Parts)");
    assert_eq!(plan_graphics(&h, 100000).colour_fills["surveyarea"].by, "Decay Summary (Parts)");

    press(&mut h, "Default 3D View");
    choose(&mut h, "Colour Fill", "Decay Summary (Parts)");
    let m = &h.state().session.model;
    let g = graphics_of(m, m.default_3d().unwrap()).unwrap();
    assert_eq!(g.colour_fills["surveyarea"].by, "Decay Summary (Parts)");
}

/// Set BIMCRAFT_DECAY_SUMMARY_DUMP to capture the populated schedule in each window theme.
#[test]
fn decay_summary_screenshots() {
    let Ok(folder) = std::env::var("BIMCRAFT_DECAY_SUMMARY_DUMP") else { return };
    std::fs::create_dir_all(&folder).unwrap();
    for (name, dark, light_canvas) in [("light", false, false), ("dark", true, false), ("dark-ui-light-canvas", true, true)] {
        let mut h = app_at(SURVEYED, 0.05);
        h.state_mut().session.execute("colour_fill", &json!({"view": 100000, "by": "Decay Summary (Parts)", "legend": [0, 6250]})).unwrap();
        h.ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
        h.state_mut().light_canvas = light_canvas;
        let docking = &mut h.state_mut().docking;
        docking.right.push(docking.left.pop().unwrap());
        h.set_size(vec2(2100.0, 980.0));
        h.run();
        open_decay_summary(&mut h);
        press_in_panel(&mut h, "Windows", "Tile Views");
        assert_eq!(h.state().arrange, crate::dock::Arrange::Tile);
        h.state_mut().canvas.fit(100000);
        h.hover_at(pos2(1550.0, 830.0));
        h.run();
        h.get_by_label("0.046 m³");
        h.render().unwrap().save(std::path::Path::new(&folder).join(format!("decay-summary-{name}.png"))).unwrap();
    }
}
