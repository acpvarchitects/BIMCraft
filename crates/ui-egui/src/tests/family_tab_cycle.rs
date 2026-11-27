//! S2: picking through overlapping elements in a family view.
use super::family_box_select::selected;
use super::family_views::{click_family, editor, open, view};
use super::*;
use crate::editor::select_box::Picked;
use bimcraft_core::family::views::Which;

// The probe lies inside both forms, away from their edges, shape handles and the centre planes.
const OVERLAP: &str = concat!(
    r#"family {"name": "Overlap", "category": "generic", "types": {"T": {}}, "forms": ["#,
    r#"{"profile": [[100, 300], [900, 300], [900, 900], [100, 900]], "to": 600},"#,
    r#"{"profile": [[500, 100], [1300, 100], [1300, 700], [500, 700]], "to": 300}]}"#,
);
const PROBE: [f64; 3] = [700.0, 500.0, 0.0];

#[test]
fn tab_over_two_overlapping_forms_in_plan_selects_the_second_then_wraps() {
    let (mut h, _) = open(OVERLAP, "Overlap");
    view(&mut h, Some(Which::Plan));
    assert!(h.state().select_by_face);
    click_family(&mut h, PROBE);
    assert_eq!(selected(&h), vec![Picked::Form(0)], "the taller form is first");
    key(&mut h, Key::Tab);
    click_family(&mut h, PROBE);
    assert_eq!(selected(&h), vec![Picked::Form(1)], "Tab then click selects the lower form");
    key(&mut h, Key::Tab);
    click_family(&mut h, PROBE);
    assert_eq!(selected(&h), vec![Picked::Form(0)], "the next Tab wraps to the taller form");
}

#[test]
fn the_apps_tab_hook_leaves_tab_and_shift_tab_to_a_family_view() {
    use eframe::App as _;

    let (mut h, _) = open(OVERLAP, "Overlap");
    view(&mut h, Some(Which::Plan));
    let at = editor(&h).views.screen_of(PROBE).unwrap();
    h.hover_at(at);
    h.run();
    let ctx = h.ctx.clone();
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        let event = Event::Key { key: Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers };
        let mut raw = egui::RawInput { events: vec![event.clone()], ..Default::default() };
        h.state_mut().raw_input_hook(&ctx, &mut raw);
        assert_eq!(raw.events, [event], "the family view receives the key");
    }
}
