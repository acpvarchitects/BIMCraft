//! FE-20's Filter in an adaptive family's modelling view, as Revit's conceptual design environment has it: the selection
//! counted by category, each checked to keep, and OK keeps what is checked. Every point (reference, placement or shape
//! handle) is one of Reference Points, every curve one of Reference Lines, and every form, solid or void, one of the family's
//! category. The Select panel's Filter while several are selected, FF, the status bar's funnel and Find's Filter Selection
//! open it while the Modify tool is in hand and something is selected; a tool of the Forms panel, picking curves, keeps it
//! shut. Nothing of it reaches the project.
use super::family_selection::{command, filtering, project};
use super::family_views::editor;
use super::*;
use crate::adaptive_view::{Draw, Form};
use crate::editor::DocTab;
use bimcraft_core::adaptive::{Operation, PointType};

fn editor_mut<'a>(h: &'a mut Harness<'_, BimApp>) -> &'a mut crate::editor::FamilyEditor {
    h.state_mut().active_family_mut().expect("a family open")
}

/// `family_temporary_hide::adaptive`'s family (four reference points on Ref. Level, a closed profile through them and a solid
/// form of it), its first point made a placement point, its second a shape handle, and a line across from the first point to
/// the third: everything selected, in the order made. Its points' ids, its two lines' (the profile, the line across) and its
/// form's.
fn everything_selected() -> (Harness<'static, BimApp>, Vec<String>, Vec<String>, String) {
    let (mut h, points, form) = super::family_temporary_hide::adaptive();
    let ed = editor_mut(&mut h);
    let d = ed.adaptive.as_mut().expect("an adaptive family");
    d.make_adaptive(&points[0]).unwrap();
    d.set_point_type(&points[1], PointType::ShapeHandle).unwrap();
    let across = d.add_chain(&[points[0].clone(), points[2].clone()], false).unwrap();
    let profile = d.nodes.iter().find(|n| matches!(n.operation, Operation::Polyline { .. })).map(|n| n.id.clone()).unwrap();
    ed.modeller.selection = d.nodes.iter().map(|n| n.id.clone()).collect();
    h.run();
    (h, points, vec![profile, across], form)
}

fn nodes(h: &Harness<BimApp>) -> usize {
    editor(h).adaptive.as_ref().map_or(0, |d| d.nodes.len())
}

#[test]
fn filter_counts_an_adaptive_familys_points_lines_and_forms_by_category_and_keeps_those_checked() {
    let (mut h, points, lines, form) = everything_selected();
    let before = project(&h);
    let made = nodes(&h);
    assert_eq!(editor(&h).modeller.selection.len(), 7);
    assert!(painted_text(&h).contains(&":7".to_string()), "the status bar counts the seven selected");
    // FF, on the modelling view's selection.
    shortcut(&mut h, "FF");
    assert!(filtering(&h), "FF opens Filter");
    // Revit's categories: the form the family's (Generic), the curves Reference Lines, every point Reference Points, whatever
    // its type; in an order of their own, the same in every language.
    let rows = ["Generic", "Reference Lines", "Reference Points"];
    let tops: Vec<f32> = rows.iter().map(|row| h.get_by_role_and_label(Role::CheckBox, row).rect().top()).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "the categories in their fixed order: {tops:?}");
    for kind in ["Extrusions", "Adaptive Points", "Lines", "Model Lines"] {
        assert!(h.query_by_role_and_label(Role::CheckBox, kind).is_none(), "no {kind}: only Revit's three");
    }
    h.get_by_label("Total selected items: 7");
    // The dialog has the keys: Delete over it takes nothing away, and Escape is its Cancel, the selection kept.
    let over = h.get_by_label("Total selected items: 7").rect().center();
    h.hover_at(over);
    h.run();
    key(&mut h, Key::Delete);
    assert!(filtering(&h), "Delete leaves the dialog open");
    assert_eq!((nodes(&h), editor(&h).modeller.selection.len()), (made, 7), "Delete over Filter deletes nothing");
    key(&mut h, Key::Escape);
    assert!(!filtering(&h), "Escape closes Filter");
    assert_eq!(editor(&h).modeller.selection.len(), 7, "Escape keeps the selection");
    // Each with its count: the form cleared leaves six, the lines four, the form checked again five.
    shortcut(&mut h, "FF");
    pick(&mut h, Role::CheckBox, "Generic");
    h.get_by_label("Total selected items: 6");
    pick(&mut h, Role::CheckBox, "Reference Lines");
    h.get_by_label("Total selected items: 4");
    pick(&mut h, Role::CheckBox, "Generic");
    h.get_by_label("Total selected items: 5");
    press(&mut h, "OK");
    assert!(!filtering(&h));
    let kept: Vec<String> = points.iter().chain(std::iter::once(&form)).cloned().collect();
    assert_eq!(editor(&h).modeller.selection, kept, "OK keeps the points and the form, in the order selected");
    assert!(painted_text(&h).contains(&":5".to_string()), "the status bar counts what is kept");
    // The Select panel's Filter, there while several are selected, on the contextual tab: Check None, then Cancel, keeps the
    // selection as it was.
    press(&mut h, "Filter");
    assert!(filtering(&h), "the contextual tab's Filter");
    h.get_by_label("Total selected items: 5");
    press(&mut h, "Check None");
    h.get_by_label("Total selected items: 0");
    press(&mut h, "Cancel");
    assert!(!filtering(&h));
    assert_eq!(editor(&h).modeller.selection, kept, "Cancel keeps the selection");
    // The Modify tab's, the same: the points cleared leave the form.
    editor_mut(&mut h).doc_tab = DocTab::Modify;
    h.run();
    press(&mut h, "Filter");
    assert!(filtering(&h), "the Modify tab's Filter");
    pick(&mut h, Role::CheckBox, "Reference Points");
    h.get_by_label("Total selected items: 1");
    press(&mut h, "OK");
    assert_eq!(editor(&h).modeller.selection, [form.as_str()], "the form alone");
    // One thing selected: no Filter on the ribbon, as in a family that isn't adaptive; the status bar's funnel and Find's
    // Filter Selection filter it.
    assert_eq!(h.query_all_by_label("Filter").count(), 0, "the Select panel's Filter waits for two");
    press(&mut h, "Filter Selection");
    assert!(filtering(&h), "the status bar's funnel");
    h.get_by_label("Total selected items: 1");
    press(&mut h, "Cancel");
    editor_mut(&mut h).modeller.selection = lines.clone();
    h.run();
    command(&mut h, "Filter Selection");
    assert!(filtering(&h), "Find's Filter Selection");
    h.get_by_label("Total selected items: 2");
    press(&mut h, "Check None");
    press(&mut h, "OK");
    assert!(editor(&h).modeller.selection.is_empty(), "nothing checked, nothing kept");
    assert_eq!(nodes(&h), made, "Filter takes nothing away from the family");
    assert_eq!(project(&h), before, "nothing of it reaches the project");
}

#[test]
fn filter_waits_for_something_selected_and_the_modify_tool() {
    let (mut h, _, lines, _) = everything_selected();
    let before = project(&h);
    // Nothing selected: no Filter on the ribbon, and FF, the funnel and Find's Filter Selection open nothing, as in a family
    // that isn't adaptive.
    editor_mut(&mut h).modeller.selection.clear();
    h.run();
    assert!(h.state().family_find_actions().contains(&"Filter Selection"), "Find lists it while the Modify tool is in hand");
    assert_eq!(h.query_all_by_label("Filter").count(), 0, "no Filter with nothing selected");
    shortcut(&mut h, "FF");
    press(&mut h, "Filter Selection");
    command(&mut h, "Filter Selection");
    assert!(!filtering(&h), "nothing to filter");
    // A tool of the Forms panel picking curves: what it picked is its own, and Filter stays shut.
    let ed = editor_mut(&mut h);
    ed.modeller.tool = Draw::Form { form: Form::Loft, void: false, first: None };
    ed.modeller.selection = lines.clone();
    h.run();
    assert!(!h.state().family_find_actions().contains(&"Filter Selection"), "Find leaves it out while a Forms tool picks curves");
    assert_eq!(h.query_all_by_label("Filter").count(), 0, "no Filter on the tool's tab");
    shortcut(&mut h, "FF");
    press(&mut h, "Filter Selection");
    assert!(!filtering(&h), "Filter waits for the Modify tool");
    assert!(matches!(editor(&h).modeller.tool, Draw::Form { form: Form::Loft, .. }), "the tool stays in hand");
    assert_eq!(editor(&h).modeller.selection, lines, "with the curves it picked");
    // The Modify tool again: the two curves selected are filtered.
    editor_mut(&mut h).modeller.tool = Draw::Modify;
    h.run();
    shortcut(&mut h, "FF");
    assert!(filtering(&h), "FF with the Modify tool");
    h.get_by_label("Total selected items: 2");
    press(&mut h, "Cancel");
    assert_eq!(editor(&h).modeller.selection, lines);
    assert_eq!(project(&h), before, "nothing of it reaches the project");
}
