//! A curve's Visible shows it where its family is placed in a project (`bimcraft_core::adaptive::Node::shown_curve`), and
//! Properties has no row for it yet: with a curve selected beside points or forms, the Visible Properties gives them, and the
//! parameter Associate Family Parameter ties theirs to, never goes to the curve, which would show in every project unseen.

use std::collections::BTreeMap;

use bimcraft_core::adaptive::Definition;
use bimcraft_core::family::{Expr, Kind};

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
    assert_eq!(visible(&d, &line), None, "the line, which has no Visible row, doesn't: it would show in a project");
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
