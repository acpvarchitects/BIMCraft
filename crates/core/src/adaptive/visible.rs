//! Visible on an adaptive family's curves: whether a curve (a line, a polyline, a spline or a Bezier, open or closed) shows where
//! its family is placed in a project. Cristiano's choice (2026-12-22): Visible only, with no Model/Reference split (Revit's Is
//! Reference Line), which would add nothing here, and off by default, so a family from before it looks as it did. A curve shown
//! is drawn as a family's model lines are, in its category's pens: in plans, sections, elevations and 3D views, picking its
//! component (`Model::component_model_lines`, `Model::component_model_line_parts`, `view3d::strokes_of`), worked out once for
//! a component's shape and kept with its builds; the plans' index holds where they reach, not them. Forms are built from their
//! curves whatever it says. Detail:
//! [adaptive families](../../../../docs/areas/adaptive-families.md#visible-curves).

use super::{Curve, Definition, Evaluated, Evaluation, Frame, MAX_NODES, Node, Operation, Placement, evaluate_node, read};
use crate::family::{Expr, Family, Val};
use crate::model::{Component, Model};
use crate::view3d::P3;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The most segments a component's visible curves are drawn with, all of them together: some 16 splines through 256 points
/// each. The curves past them, in the family's order, are left out, so a family of a thousand long curves can't fill memory
/// with every copy placed (a family's own model lines are held to [`crate::family::MAX_LINES`]).
pub(crate) const MAX_SHOWN_SEGMENTS: usize = 4096;

#[cfg(test)]
thread_local! {
    static WORKED_OUT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many times this thread has worked out a definition's visible curves ([`Definition::visible_curves`]), since it began.
#[cfg(test)]
pub(crate) fn worked_out() -> usize {
    WORKED_OUT.with(std::cell::Cell::get)
}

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

    /// Its operation made `operation`, as Properties makes it when its Operation is changed. Made a curve from a point or a
    /// form, or one of them from a curve, it leaves its Visible behind (unset): a point's or a form's doesn't make the curve
    /// it becomes show in a project, nor a curve's the point or the form, as Properties with several selected keeps them apart.
    pub fn set_operation(&mut self, operation: Operation) {
        let was = self.is_curve();
        self.operation = operation;
        if self.is_curve() != was {
            self.appearance.visible = None;
        }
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
    /// every element up to the last of them is, in its order, so each stands where its whole evaluation puts it (forms are
    /// built in turn, within one budget of triangles), and no form is composed into pieces ([`Definition::evaluate_first`]).
    /// One that doesn't work out is left out, and so are those past [`MAX_SHOWN_SEGMENTS`] segments in all: the first that
    /// would pass them, and every one after it.
    pub fn visible_curves(&self, values: &BTreeMap<String, Val>, placement: &Placement, project: Frame) -> Vec<Vec<P3>> {
        let Some((shown, report)) = self.shown_evaluation(values, placement, project) else { return Vec::new() };
        let mut room = MAX_SHOWN_SEGMENTS;
        shown
            .iter()
            .filter_map(|id| match report.values.get(*id) {
                Some(Evaluated::Curve { curve }) => drawn(curve),
                _ => None,
            })
            .map_while(|line| {
                room = room.checked_sub(line.len().saturating_sub(1))?;
                Some(line)
            })
            .collect()
    }

    /// Its curves that show for `values` ([`Node::shown_curve`]), by id in its order, and the evaluation
    /// [`Definition::visible_curves`] draws them from: of them and what they are drawn from; where that takes in a form, of
    /// every element up to the last of them, in its order ([`Definition::evaluate_first`]), so each stands where the whole
    /// evaluation puts it (forms are built in turn, within one budget of triangles), with no form after them built and none
    /// composed into pieces (no void cut). None where none shows, or the placement doesn't read.
    pub(super) fn shown_evaluation(
        &self,
        values: &BTreeMap<String, Val>,
        placement: &Placement,
        project: Frame,
    ) -> Option<(Vec<&str>, Evaluation)> {
        let mut shown: Vec<&str> = Vec::new();
        let mut through = 0;
        for (k, n) in self.nodes.iter().enumerate() {
            if n.shown_curve(values) {
                shown.push(n.id.as_str());
                through = k + 1;
            }
        }
        if shown.is_empty() {
            return None;
        }
        #[cfg(test)]
        WORKED_OUT.with(|n| n.set(n.get() + 1));
        let nodes: BTreeMap<&str, &Node> = self.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        if takes_a_form(&shown, &nodes) {
            let report = self.evaluate_first(values, placement, project, through);
            return Some((shown, report));
        }
        if placement.check().is_err() || self.nodes.len() > MAX_NODES {
            return None;
        }
        let mut report = Evaluation { placement: placement.clone(), project, ..Evaluation::default() };
        self.begin(&mut report);
        let mut failed = BTreeSet::new();
        for &id in &shown {
            evaluate_node(id, &nodes, &self.profiles, values, placement, &mut report, &mut failed, &mut Vec::new());
        }
        Some((shown, report))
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
    /// Adaptive component `c`'s curves that show in a project ([`Definition::visible_curves`]), its family `f`'s for `values`
    /// (its type's and its own, [`Family::values`]), as segments in its own axes, unmirrored: what a view places as it places
    /// its family's model lines (mirrored if it is, then by [`Model::component_placement`]). Worked out once for its shape
    /// ([`Model::shape_key`], which holds all they are worked out from) and kept with the shapes plans build, so a plan drawn
    /// again, a 3D view and a section's pick find them. None, neither keyed nor kept, for a family that isn't adaptive or
    /// shows no curve for `values`.
    pub(crate) fn adaptive_curve_segments(&self, c: &Component, f: &Family, values: &BTreeMap<String, Val>) -> Arc<Vec<[P3; 2]>> {
        self.adaptive_curve_segments_keyed(c, f, values, || Arc::new(self.shape_key(c)))
    }

    /// [`Model::adaptive_curve_segments`], `key` giving `c`'s shape key ([`Model::shape_key`]), which a drawing has at hand.
    pub(crate) fn adaptive_curve_segments_keyed(
        &self,
        c: &Component,
        f: &Family,
        values: &BTreeMap<String, Val>,
        key: impl FnOnce() -> Arc<crate::component_geometry::Key>,
    ) -> Arc<Vec<[P3; 2]>> {
        if !f.adaptive.as_ref().is_some_and(|d| d.nodes.iter().any(|n| n.shown_curve(values))) {
            return Arc::default();
        }
        let key = key();
        if let Some(kept) = crate::component_geometry::kept_curves(self, &key) {
            return kept;
        }
        let segments = Arc::new(self.adaptive_curve_segments_afresh(c, f, values));
        crate::component_geometry::keep_curves(self, key, &segments);
        segments
    }

    /// [`Model::adaptive_curve_segments`] worked out afresh, neither looked for nor kept: what the plans' index finds where
    /// they reach from, once for each shape, under a lock of its own that the store's is never taken inside. Evaluated as its
    /// forms are (`Model::component_family_pieces`): on its own placement, else its family's test placement, and the
    /// project's axes in its own. Held with no room to spare, so what the store keeps takes what it counts.
    pub(crate) fn adaptive_curve_segments_afresh(&self, c: &Component, f: &Family, values: &BTreeMap<String, Val>) -> Vec<[P3; 2]> {
        let Some(d) = &f.adaptive else { return Vec::new() };
        let Ok(project) = self.component_project(c) else { return Vec::new() };
        let lines = d.visible_curves(values, c.adaptive.as_ref().unwrap_or(&d.preview), project);
        let mut segments = Vec::with_capacity(lines.iter().map(|line| line.len().saturating_sub(1)).sum());
        for line in &lines {
            segments.extend(line.iter().zip(line.iter().skip(1)).map(|(a, b)| [*a, *b]));
        }
        segments
    }
}
