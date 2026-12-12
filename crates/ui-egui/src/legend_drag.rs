//! A colour fill's legend dragged in a plan, a section or an elevation, or a 3D view: a press on it with Modify holds it, its
//! outline follows the pointer, and letting go runs `colour_fill {view, category, legend}`, one step to undo. Where it
//! stands is the view's own, so a view that follows a template keeps following it. The core says where each legend is
//! drawn and where one let go stands (`render::legend_boxes`, `render::legend_at`, `render::legend_corner`).

use bimcraft_core::geom::P2;
use bimcraft_core::model::{Id, Model};
use bimcraft_core::render::{self, Drawing};
use egui::{Painter, PointerButton, Pos2, Rect, Response, Stroke, StrokeKind, Ui};
use serde_json::json;

use crate::canvas::Place;
use crate::style::pal;
use crate::{BimApp, Tool};

/// A legend a drag holds: the view it stands in, the category it keys, and where the press took it, from its top left, px of
/// the drawing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LegendDrag {
    view: Id,
    category: String,
    grab: (f32, f32),
}

/// Point `p` on screen, as px of the drawing `place` puts there.
fn own(place: Place, p: Pos2) -> (f32, f32) {
    ((p.x - place.origin.x) / place.k, (p.y - place.origin.y) / place.k)
}

impl BimApp {
    /// A drag from a legend of view `view`, drawn as `d` at `place`, where `free` (nothing else of the view took the press):
    /// held while it goes, and on release the legend placed where its box was let go. True while a legend of this view is
    /// held, the frame it is let go in too, so the view's own drags (a box, the hand) wait.
    pub(crate) fn legend_drag(&mut self, ui: &Ui, response: &Response, view: Id, d: &Drawing, place: Place, free: bool) -> bool {
        // A press anywhere in the view lets go of a legend a drag elsewhere left held.
        if response.drag_started_by(PointerButton::Primary) {
            let o = ui.input(|i| i.pointer.press_origin()).map(|o| own(place, o)).filter(|_| free && self.tool == Tool::Modify);
            self.legend_drag = o.and_then(|o| {
                let b = render::legend_at(&self.session.model, view, d, o)?;
                Some(LegendDrag { view, category: b.category, grab: (o.0 - b.lo.0, o.1 - b.lo.1) })
            });
        }
        let Some(held) = self.legend_drag.clone().filter(|h| h.view == view) else { return false };
        if response.drag_stopped() {
            self.legend_drag = None;
            if let Some(q) = ui.input(|i| i.pointer.latest_pos()).map(|q| own(place, q)) {
                let P2(x, y) = render::legend_corner(&self.session.model, view, d, (q.0 - held.grab.0, q.1 - held.grab.1));
                self.run("colour_fill", json!({"view": view, "category": held.category, "legend": [x, y]}));
            }
        }
        true
    }

    /// While a legend of view `view` is held, the outline of where it would be let go, over `d` drawn at `place`.
    pub(crate) fn legend_drag_overlay(&self, ui: &Ui, p: &Painter, view: Id, d: &Drawing, place: Place) {
        overlay(self.legend_drag.as_ref(), &self.session.model, ui, p, (view, d, place));
    }
}

/// While `held` is a legend of view `view` of model `m`, the outline of where it would be let go, over `d` drawn at `place`:
/// for a view whose own state is borrowed while it paints (the 3D view's).
pub(crate) fn overlay(held: Option<&LegendDrag>, m: &Model, ui: &Ui, p: &Painter, (view, d, place): (Id, &Drawing, Place)) {
    let Some(held) = held.filter(|h| h.view == view) else { return };
    let Some(b) = render::legend_boxes(m, view, d).into_iter().find(|b| b.category == held.category) else { return };
    let Some(q) = ui.input(|i| i.pointer.latest_pos()).map(|q| own(place, q)) else { return };
    let lo = (q.0 - held.grab.0, q.1 - held.grab.1);
    let hi = (lo.0 + b.hi.0 - b.lo.0, lo.1 + b.hi.1 - b.lo.1);
    p.rect_stroke(Rect::from_min_max(place.pos(lo), place.pos(hi)), 0.0, Stroke::new(1.5, pal().accent), StrokeKind::Middle);
}
