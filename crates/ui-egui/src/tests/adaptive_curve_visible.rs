//! A curve's Visible shows it where its family is placed in a project (`bimcraft_core::adaptive::Node::shown_curve`), off
//! unless it says otherwise. Properties shows it as a point's and a form's: a tick under Graphics, with Revit's "=" to tie it
//! to a yes/no parameter, driven here as a user drives it, the curve clicked in the modelling view and the tick clicked. With
//! several selected, a curve's Visible, ticked or tied, goes to the other curves selected alone, and a point's or a form's
//! never goes to a curve: it draws the curve in every project the family is placed in, so only a curve's row changes it.

use std::collections::BTreeMap;

use super::*;
use bimcraft_core::adaptive::Definition;
use bimcraft_core::family::{Expr, Kind, Val};
use egui::accesskit::Toggled;
use egui_kittest::kittest::NodeT;

use crate::adaptive_editor::{Associating, Field, Shared, Tied};

/// A point, a line from it, and another point: selected in that order.
fn point_line_point() -> (Definition, [String; 3]) {
    let mut d = Definition::default();
    let first = d.add_point([0., 0., 0.]);
    let end = d.add_point([1000., 0., 0.]);
    let line = d.add_chain(&[first.clone(), end], false).expect("a line");
    let other = d.add_point([0., 800., 0.]);
    (d, [first, line, other])
}

fn visible(d: &Definition, id: &str) -> Option<Expr> {
    d.nodes.iter().find(|n| n.id == id).expect("the element").appearance.visible.clone()
}

#[test]
fn visible_ticked_with_a_point_and_a_line_selected_goes_to_the_points_and_not_the_line() {
    let (mut d, [first, line, other]) = point_line_point();
    let shared = Shared::of(&d, &[first.clone(), line.clone(), other.clone()]).expect("several selected");
    // Visible ticked in the first's row.
    if let Some(n) = d.nodes.iter_mut().find(|n| n.id == first) {
        n.appearance.visible = Some(Expr::Number(1.));
    }
    assert_eq!(shared.apply(&mut d), None);
    assert_eq!(visible(&d, &other), Some(Expr::Number(1.)), "the other point takes it");
    assert_eq!(visible(&d, &line), None, "the line keeps its own: the point's would show it in a project");
}

#[test]
fn visible_tied_to_a_parameter_with_a_point_and_a_line_selected_ties_the_points_alone() {
    let (mut d, [first, line, other]) = point_line_point();
    let a = Associating {
        id: first.clone(),
        field: Field::Visible,
        kind: Kind::YesNo,
        label: "Visible".into(),
        chosen: Some("Show".into()),
        new: None,
        of: None,
        others: vec![line.clone(), other.clone()],
    };
    d.tie(&a, &BTreeMap::new());
    assert_eq!(visible(&d, &first), Some(Expr::Formula("Show".into())));
    assert_eq!(visible(&d, &other), Some(Expr::Formula("Show".into())), "the other point is tied with it");
    assert_eq!(visible(&d, &line), None, "the line isn't");
}

/// The middle of [`edges`]'s line, away from its ends.
const LINE: [f64; 3] = [3000., 750., 0.];

/// An adaptive family, Edges, open in its document on a window wide enough for its modelling view: a closed outline through
/// four points on the work plane and a solid form of it 1000 high, a line east of them whose Visible is `line_visible`, and a
/// point standing alone west of them; and two parameters, Show Edges (Yes/No, on) and Edge Offset (a length). The ids of the
/// line, the outline, the point and the form.
fn edges(line_visible: Option<Expr>) -> (Harness<'static, BimApp>, [String; 4]) {
    let mut d = Definition::default();
    let corners: Vec<String> =
        [[0., 0., 0.], [2000., 0., 0.], [2000., 1500., 0.], [0., 1500., 0.]].into_iter().map(|p| d.add_point(p)).collect();
    let outline = d.add_chain(&corners, true).expect("a closed outline");
    let form = d.create_form(std::slice::from_ref(&outline), 1000., false).expect("a solid form");
    let ends = [d.add_point([3000., 0., 0.]), d.add_point([3000., 1500., 0.])];
    let line = d.add_chain(&ends, false).expect("a line");
    let point = d.add_point([-1000., 750., 0.]);
    if let Some(n) = d.nodes.iter_mut().find(|n| n.id == line) {
        n.appearance.visible = line_visible;
    }
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    let parameters = json!([{"name": "Show Edges", "kind": "yesno", "value": true}, {"name": "Edge Offset", "value": 100}]);
    let family = json!({"name": "Edges", "types": {"A": {}}, "parameters": parameters, "adaptive": d});
    h.state_mut().session.execute("family", &family).expect("the family");
    h.state_mut().edit_family("Edges");
    h.run();
    (h, [line, outline, point, form])
}

fn definition(h: &Harness<BimApp>) -> Definition {
    h.state().active_family().and_then(|e| e.adaptive.clone()).expect("an adaptive family in the editor")
}

/// The values of the type the family document previews.
fn values(h: &Harness<BimApp>) -> BTreeMap<String, Val> {
    h.state().active_family().map(|e| e.values()).unwrap_or_default()
}

fn selected(h: &Harness<BimApp>) -> Vec<String> {
    h.state().active_family().map(|e| e.modeller.selection.clone()).unwrap_or_default()
}

/// A click in the modelling view at model point `p`, holding `modifiers`, with the Modify tool it opens on.
fn click_model(h: &mut Harness<BimApp>, p: [f64; 3], modifiers: Modifiers) {
    let pos = h.state().active_family().map(|e| e.modeller.screen(p)).expect("the family's document");
    h.hover_at(pos);
    h.run();
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers });
    }
    h.run();
}

/// A control of Properties named `label`, brought into sight first as a user scrolls the palette to it, then clicked.
fn press_seen(h: &mut Harness<BimApp>, role: Role, label: &str) {
    h.get_by_role_and_label(role, label).scroll_to_me();
    h.run();
    h.get_by_role_and_label(role, label).click();
    h.run();
}

/// Properties' Visible tick clicked.
fn tick(h: &mut Harness<BimApp>) {
    press_seen(h, Role::CheckBox, "Visible");
}

/// Revit's "=" at the end of the Visible row pressed: Associate Family Parameter.
fn equals(h: &mut Harness<BimApp>) {
    press_seen(h, Role::Button, "Associate Family Parameter: Visible");
}

fn ticked(h: &Harness<BimApp>) -> bool {
    h.get_by_role_and_label(Role::CheckBox, "Visible").accesskit_node().toggled() == Some(Toggled::True)
}

fn greyed(h: &Harness<BimApp>) -> bool {
    h.get_by_role_and_label(Role::CheckBox, "Visible").accesskit_node().is_disabled()
}

#[test]
fn a_curve_selected_shows_graphics_visible_unticked_and_ticking_it_shows_the_curve_in_a_project() {
    let (mut h, [line, ..]) = edges(None);
    click_model(&mut h, LINE, Modifiers::NONE);
    assert_eq!(selected(&h), std::slice::from_ref(&line), "the line clicked is selected");
    // Its Properties: Visible under Graphics, before its relationship, unticked as a curve is unless it says otherwise.
    let row = h.get_by_role_and_label(Role::CheckBox, "Visible").rect();
    let graphics = h.get_by_role_and_label(Role::Button, "Graphics").rect();
    let relationship = h.get_by_role_and_label(Role::Button, "Relationship").rect();
    assert!(graphics.bottom() <= row.top() && row.bottom() <= relationship.top(), "{graphics:?} {row:?} {relationship:?}");
    assert!(!ticked(&h) && !greyed(&h));
    assert!(h.query_by_role_and_label(Role::ComboBox, "Show Reference Planes").is_none(), "no row of a point's");
    assert_eq!(visible(&definition(&h), &line), None, "showing it changes nothing");
    // Ticked: the family's definition has the line shown in a project.
    tick(&mut h);
    assert!(ticked(&h));
    let d = definition(&h);
    assert_eq!(visible(&d, &line), Some(Expr::Number(1.)));
    let values = values(&h);
    assert!(d.nodes.iter().any(|n| n.id == line && n.shown_curve(&values)), "the line shows where the family is placed");
    assert_eq!(d.nodes.iter().filter(|n| n.shown_curve(&values)).count(), 1, "the outline stays hidden");
}

#[test]
fn a_curves_visible_is_tied_to_a_yes_no_parameter_through_equals_as_a_points_is() {
    let (mut h, [line, ..]) = edges(None);
    click_model(&mut h, LINE, Modifiers::NONE);
    assert_eq!(selected(&h), std::slice::from_ref(&line));
    // "=": Associate Family Parameter for a Yes/No, which offers the family's Yes/No and not its length.
    equals(&mut h);
    assert!(h.query_by_label("Parameter type: Yes/No").is_some(), "the dialog is for a Yes/No");
    assert!(h.query_by_label("Show Edges").is_some());
    assert!(h.query_by_label("Edge Offset").is_none(), "a length is not offered for a Yes/No");
    // New Parameter makes a Yes/No, a type's, starting from what the row came to: off.
    press(&mut h, "New Parameter");
    type_into(&mut h, "Name:", "Edge Shown");
    press(&mut h, "OK");
    press(&mut h, "OK");
    assert!(h.query_by_label("Associate Family Parameter").is_none(), "OK closes it");
    let kinds = h.state().active_family().map(|e| e.parameter_kinds()).unwrap_or_default();
    assert!(kinds.contains(&("Edge Shown".into(), Kind::YesNo)), "{kinds:?}");
    assert_eq!(values(&h).get("Edge Shown"), Some(&Val::Number(0.)));
    assert_eq!(visible(&definition(&h), &line), Some(Expr::Formula("Edge Shown".into())));
    assert!(greyed(&h) && !ticked(&h), "tied, the tick is greyed and shows what the parameter comes to");
    // Tied to Show Edges, which is on: ticked, and the line shows in a project.
    equals(&mut h);
    press(&mut h, "Show Edges");
    press(&mut h, "OK");
    let d = definition(&h);
    assert_eq!(visible(&d, &line), Some(Expr::Formula("Show Edges".into())));
    assert!(greyed(&h) && ticked(&h));
    let values = values(&h);
    assert!(d.nodes.iter().any(|n| n.id == line && n.shown_curve(&values)));
    // <None> unties it, keeping what it came to.
    equals(&mut h);
    press(&mut h, "<None>");
    press(&mut h, "OK");
    assert_eq!(visible(&definition(&h), &line), Some(Expr::Number(1.)));
    assert!(!greyed(&h) && ticked(&h));
}

#[test]
fn visible_ticked_with_several_curves_selected_goes_to_every_curve_and_never_a_point_or_a_form() {
    let (mut h, [line, outline, point, form]) = edges(None);
    // The line, then with Ctrl the outline (on its south side, away from its corners), the lone point and the form (its top).
    click_model(&mut h, LINE, Modifiers::NONE);
    click_model(&mut h, [1000., 0., 0.], Modifiers::CTRL);
    click_model(&mut h, [-1000., 750., 0.], Modifiers::CTRL);
    click_model(&mut h, [1000., 750., 1000.], Modifiers::CTRL);
    assert_eq!(selected(&h), [line.clone(), outline.clone(), point.clone(), form.clone()]);
    // One palette, the first's rows: the line's Visible, ticked there.
    assert!(!ticked(&h));
    tick(&mut h);
    let d = definition(&h);
    assert_eq!(visible(&d, &line), Some(Expr::Number(1.)));
    assert_eq!(visible(&d, &outline), Some(Expr::Number(1.)), "the other curve takes it");
    assert_eq!(visible(&d, &point), None, "the point keeps its own");
    assert_eq!(visible(&d, &form), None, "the form keeps its own");
    // "=" ties every curve selected to Show Edges, and neither the point nor the form.
    equals(&mut h);
    press(&mut h, "Show Edges");
    press(&mut h, "OK");
    let d = definition(&h);
    for curve in [&line, &outline] {
        assert_eq!(visible(&d, curve), Some(Expr::Formula("Show Edges".into())), "{curve}");
    }
    assert_eq!(visible(&d, &point), None, "the point isn't tied");
    assert_eq!(visible(&d, &form), None, "the form isn't tied");
}

#[test]
fn a_curve_whose_visible_came_in_on_shows_it_ticked_and_unticking_it_turns_it_off() {
    // As a family a test build saved may have it: a line given a point's Visible beside it, which shows it in a project.
    let (mut h, [line, ..]) = edges(Some(Expr::Number(1.)));
    assert!(definition(&h).shows_curves());
    click_model(&mut h, LINE, Modifiers::NONE);
    assert_eq!(selected(&h), std::slice::from_ref(&line));
    assert!(ticked(&h) && !greyed(&h), "Properties shows the Visible it came in with");
    tick(&mut h);
    assert!(!ticked(&h));
    let d = definition(&h);
    assert_eq!(visible(&d, &line), Some(Expr::Number(0.)));
    assert!(!d.shows_curves(), "no curve of the family shows in a project");
}
