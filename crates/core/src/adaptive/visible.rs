//! Visible on an adaptive family's curves: whether a curve (a line, a polyline, a spline or a Bezier, open or closed) shows where
//! its family is placed in a project. Cristiano's choice (2026-12-22): Visible only, with no Model/Reference split (Revit's Is
//! Reference Line), which would add nothing here, and off by default, so a family from before it looks as it did. A curve shown
//! is drawn as a family's model lines are, in its category's pens: in plans, sections, elevations and 3D views, picking its
//! component (`Model::component_model_lines`, `Model::component_model_line_parts`, `view3d::strokes_of`). Forms are built from
//! their curves whatever it says. Detail: [adaptive families](../../../../docs/areas/adaptive-families.md#visible-curves).

use super::{Curve, Definition, Evaluated, Evaluation, Frame, MAX_NODES, Node, Operation, Placement, evaluate_node, read};
use crate::family::{Expr, Family, Val};
use crate::model::{Component, Model};
use crate::view3d::P3;
use std::collections::{BTreeMap, BTreeSet};

impl Node {
    /// Whether it is a curve: a line, a polyline, a spline or a Bezier, open or closed.
    pub fn is_curve(&self) -> bool {
        matches!(self.operation, Operation::Line { .. } | Operation::Polyline { .. } | Operation::Spline { .. } | Operation::Bezier { .. })
    }

    /// Whether it is a curve that shows in a project for `values`: its Visible is set and reads other than 0. Unset, 0, or a
    /// formula that doesn't read (one naming no number), it doesn't show, and nothing fails for it: forms are built from it
    /// all the same.
    pub fn shown_curve(&self, values: &BTreeMap<String, Val>) -> bool {
        self.is_curve() && self.appearance.visible.as_ref().and_then(|e| read(e, values).ok()).is_some_and(|n| n != 0.)
    }
}

impl Definition {
    /// Whether any of its curves may show in a project: one whose Visible is set to anything but 0. Where none may, a component
    /// of it has no curve worked out to be drawn.
    pub fn shows_curves(&self) -> bool {
        self.nodes.iter().any(|n| n.is_curve() && n.appearance.visible.as_ref().is_some_and(|e| *e != Expr::Number(0.)))
    }

    /// Its curves that show in a project for `values` ([`Node::shown_curve`]), evaluated on `placement` with the project's axes
    /// `project` in its own, as [`Definition::evaluate_in`] evaluates them, in the order it has them; each as it is drawn: a
    /// polyline through its points, a spline's and a Bezier's as finely as a form is built from them ([`Curve::samples`]), a
    /// closed one back to its first. Only they and what they are drawn from are worked out, unless that takes in a form: then
    /// the whole definition is, so each stands where its whole evaluation puts it (forms are built in turn, within one budget
    /// of triangles). One that doesn't work out is left out.
    pub fn visible_curves(&self, values: &BTreeMap<String, Val>, placement: &Placement, project: Frame) -> Vec<Vec<P3>> {
        let shown: Vec<&str> = self.nodes.iter().filter(|n| n.shown_curve(values)).map(|n| n.id.as_str()).collect();
        if shown.is_empty() {
            return Vec::new();
        }
        let nodes: BTreeMap<&str, &Node> = self.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let report = if takes_a_form(&shown, &nodes) {
            self.evaluate_in(values, placement, project)
        } else {
            if placement.check().is_err() || self.nodes.len() > MAX_NODES {
                return Vec::new();
            }
            let mut report = Evaluation { placement: placement.clone(), project, ..Evaluation::default() };
            self.begin(&mut report);
            let mut failed = BTreeSet::new();
            for &id in &shown {
                evaluate_node(id, &nodes, &self.profiles, values, placement, &mut report, &mut failed, &mut Vec::new());
            }
            report
        };
        shown
            .iter()
            .filter_map(|id| match report.values.get(*id) {
                Some(Evaluated::Curve { curve }) => drawn(curve),
                _ => None,
            })
            .collect()
    }
}

/// Whether any of `ids`, or anything they are drawn from, is a form.
fn takes_a_form<'a>(ids: &[&'a str], nodes: &BTreeMap<&str, &'a Node>) -> bool {
    let mut seen = BTreeSet::new();
    let mut next: Vec<&'a str> = ids.to_vec();
    while let Some(id) = next.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(&node) = nodes.get(id) else { continue };
        if node.is_form() {
            return true;
        }
        next.extend(node.dependencies());
    }
    false
}

/// `curve` as it is drawn: through its samples, a closed one back to its first; none where a point isn't of finite numbers.
fn drawn(curve: &Curve) -> Option<Vec<P3>> {
    let mut points = curve.samples();
    if curve.closed
        && let Some(&first) = points.first()
    {
        points.push(first);
    }
    (points.len() >= 2 && points.iter().flatten().all(|v| v.is_finite())).then_some(points)
}

impl Family {
    /// Whether its components draw lines of its own in a project: its model lines (FE-15), or an adaptive family's curves made
    /// visible ([`Definition::shows_curves`]). Where it doesn't, a view skips them without working anything out.
    pub fn shows_lines(&self) -> bool {
        !self.model_lines.is_empty() || self.adaptive.as_ref().is_some_and(Definition::shows_curves)
    }
}

impl Model {
    /// Adaptive component `c`'s curves that show in a project ([`Definition::visible_curves`]), its family `f`'s for `values`,
    /// as segments in its own axes, unmirrored: what a view places as it places its family's model lines (mirrored if it is,
    /// then by [`Model::component_placement`]). Evaluated as its forms are (`Model::component_family_pieces`): on its own
    /// placement, else its family's test placement, and the project's axes in its own. None for a family that isn't adaptive.
    pub(crate) fn adaptive_curve_segments(&self, c: &Component, f: &Family, values: &BTreeMap<String, Val>) -> Vec<[P3; 2]> {
        let Some(d) = &f.adaptive else { return Vec::new() };
        let Ok(project) = self.component_project(c) else { return Vec::new() };
        d.visible_curves(values, c.adaptive.as_ref().unwrap_or(&d.preview), project)
            .iter()
            .flat_map(|line| line.iter().zip(line.iter().skip(1)).map(|(a, b)| [*a, *b]))
            .collect()
    }
}
