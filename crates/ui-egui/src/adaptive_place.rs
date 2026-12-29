//! An adaptive component in a plan, as Revit places and edits one: with Component and an adaptive family, each click places
//! the next adaptive point (on the level, or on another adaptive instance's point within reach) and the last places the
//! instance (`adaptive_place`, its frames the project's); Escape forgets the points clicked. In the 3D view a click also
//! puts a point on a divided surface's node shown (`divided.rs`), where it stands square to the face and which it follows.
//! An adaptive instance selected alone has a grip on each adaptive point, which a drag moves over the plan (`adaptive_move`,
//! one undo step).
use bimcraft_core::adaptive::Frame;
use bimcraft_core::geom::P2;
use bimcraft_core::ids::Guid;
use bimcraft_core::library::Kind;
use bimcraft_core::model::{Element, Id, Model};
use bimcraft_core::render::View;
use egui::{Align2, FontId, PointerButton, Pos2, Rect, Response, Stroke, StrokeKind, Ui, vec2};
use serde_json::json;

use crate::lang::tf;
use crate::style::pal;
use crate::{BimApp, Status, Tool};

/// How near, px, a click must be to another instance's adaptive point to snap to it, and to a grip to hold it.
const REACH: f32 = 10.0;

impl BimApp {
    /// How many adaptive points the family the Component tool places has; none for a family that isn't adaptive.
    pub(crate) fn adaptive_count(&self) -> Option<u32> {
        if !matches!(self.tool, Tool::Component) {
            return None;
        }
        let (family, _) = self.placing()?;
        let d = self.session.model.families.get(&family)?.adaptive.as_ref()?;
        Some(d.next_number() - 1).filter(|n| *n > 0)
    }

    /// The family and type the Component tool places chosen as `pair`, from the Type Selector or Type Properties while it is in
    /// hand: another family starts its adaptive points again, another type of the same family goes on with them
    /// ([`Self::check_adaptive_clicks`]).
    pub(crate) fn place_type(&mut self, pair: Option<(String, String)>) {
        self.component = pair;
        self.check_adaptive_clicks();
    }

    /// The family the Component tool places and how many adaptive points it has: what points clicked are clicked for.
    fn adaptive_of(&self) -> Option<(Guid, u32)> {
        let n = self.adaptive_count()?;
        let (family, _) = self.placing()?;
        self.session.model.library.guid(&Kind::Family, &family).map(|guid| (guid, n))
    }

    /// What the status says once `done` of a family's `n` adaptive points are clicked: which to click next.
    fn next_point_note(done: usize, n: u32) -> String {
        tf("Adaptive point {} placed: click point {} of {}.", &[&done.to_string(), &(done + 1).to_string(), &n.to_string()])
    }

    /// Lets the points clicked go, and the status's note asking for the next, as Escape does, once the tool places another
    /// family than the one they were clicked for, or that family has another count of points: chosen, loaded again, or gone with
    /// an undo. A point clicked on a node of a divided surface that is gone stays where it was clicked, on nothing.
    pub(crate) fn check_adaptive_clicks(&mut self) {
        let elements = &self.session.model.elements;
        self.adaptive_hosts.retain(|_, (surface, _, _)| elements.contains_key(*surface));
        if !self.adaptive_clicks.is_empty() && self.adaptive_for != self.adaptive_of() {
            self.forget_adaptive_clicks();
        }
    }

    /// Lets the points clicked go, what is shown from them, and the note asking for the next: only that note, as the status may
    /// say something else by now.
    pub(crate) fn forget_adaptive_clicks(&mut self) {
        if self.adaptive_for.is_some_and(|(_, n)| self.status.text == Self::next_point_note(self.adaptive_clicks.len(), n)) {
            self.status = Status::default();
        }
        self.adaptive_clicks.clear();
        self.adaptive_hosts.clear();
        self.place_preview.forget();
    }

    /// Every adaptive instance's adaptive points in the project, each with the instance it is of: what a click snaps to. The
    /// Component tool's preview keeps them for the model (`PlacePreview::snaps`).
    pub(crate) fn adaptive_snaps(m: &Model) -> Vec<(Id, [f64; 3])> {
        m.elements
            .iter()
            .filter_map(|(id, e)| match e {
                Element::Component(c) => {
                    let id = *id;
                    Some(m.adaptive_points(c).into_iter().map(move |(_, f)| (id, f.origin)))
                }
                _ => None,
            })
            .flatten()
            .collect()
    }

    /// Another adaptive instance's point within reach of pixel `at` of plan `v`, the nearest: where a click there puts the next
    /// point, and where the Component tool shows it before the click.
    pub(crate) fn adaptive_near(m: &Model, v: &View, at: (f32, f32)) -> Option<[f64; 3]> {
        Self::adaptive_near_in(&Self::adaptive_snaps(m), v, at).map(|(_, p)| p)
    }

    /// Of `snaps` (`adaptive_snaps`), the point within reach of pixel `at` of plan `v`, the nearest, and the instance it is of.
    pub(crate) fn adaptive_near_in(snaps: &[(Id, [f64; 3])], v: &View, at: (f32, f32)) -> Option<(Id, [f64; 3])> {
        snaps
            .iter()
            .map(|(id, p)| ((*id, *p), v.px(P2(p[0], p[1]))))
            .map(|(p, q)| (p, (q.0 - at.0).hypot(q.1 - at.1)))
            .filter(|(_, d)| *d <= REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p)
    }

    /// The next adaptive point at pixel `at` of plan `v` on `level`: another instance's point within reach, else where the
    /// plan's snaps put it, at the level's height. The last of the family's points places the instance.
    pub(crate) fn adaptive_click(&mut self, m: &Model, level: Id, v: &View, at: (f32, f32)) {
        if self.adaptive_count().is_none() {
            return;
        }
        let p = Self::adaptive_near(m, v, at).unwrap_or_else(|| {
            let q = self.snap_point(m, level, v, at, &[], false);
            [q.0, q.1, m.elevation(level)]
        });
        self.adaptive_point(p, None, Some(level));
    }

    /// Adaptive point `p` clicked, on `node` (a divided surface, its u and v) if it is on one: the next point of the instance
    /// the Component tool places; the last places it (`adaptive_place`, on `level` when one is given), each point on a node
    /// standing on it.
    pub(crate) fn adaptive_point(&mut self, p: [f64; 3], node: Option<(Id, u32, u32)>, level: Option<Id>) {
        let Some(n) = self.adaptive_count() else { return };
        let Some((family, ty)) = self.placing() else { return };
        self.check_adaptive_clicks();
        self.adaptive_for = self.adaptive_of();
        self.adaptive_clicks.push(p);
        let done = self.adaptive_clicks.len() as u32;
        if let Some(node) = node {
            self.adaptive_hosts.insert(done, node);
        }
        if done < n {
            self.status = Status { text: Self::next_point_note(self.adaptive_clicks.len(), n), error: false };
            return;
        }
        let frames: serde_json::Map<String, serde_json::Value> = std::mem::take(&mut self.adaptive_clicks)
            .into_iter()
            .enumerate()
            .map(|(k, p)| ((k + 1).to_string(), json!(Frame::at(p))))
            .collect();
        let hosts: serde_json::Map<String, serde_json::Value> = std::mem::take(&mut self.adaptive_hosts)
            .into_iter()
            .map(|(k, (surface, u, v))| (k.to_string(), json!({"on": "node", "surface": surface, "u": u, "v": v})))
            .collect();
        let mut placement = json!({"adaptive": {"frames": frames}});
        if !hosts.is_empty() {
            placement["adaptive"]["hosts"] = serde_json::Value::Object(hosts);
        }
        if let Some(level) = level {
            placement["level"] = json!(level);
        }
        self.run("adaptive_place", json!({"family": family, "type": ty, "placements": [placement]}));
    }

    /// The adaptive instance selected alone, with Modify: the one whose adaptive points are grips.
    fn adaptive_gripped(&self) -> Option<Id> {
        match (self.selection.as_slice(), &self.tool) {
            (&[id], Tool::Modify) => match self.session.model.elements.get(id) {
                Some(Element::Component(c)) if !self.session.model.adaptive_points(c).is_empty() => Some(id),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether a drag from pixel `origin` would take hold of a grip of the adaptive instance selected.
    pub(crate) fn adaptive_grip_at(&self, v: &View, rect: Rect, origin: Pos2) -> Option<(Id, u32)> {
        let id = self.adaptive_gripped()?;
        let Some(Element::Component(c)) = self.session.model.elements.get(id) else { return None };
        let at = |p: [f64; 3]| crate::canvas::pos(rect.min, v.px(P2(p[0], p[1])));
        self.session.model.adaptive_points(c).into_iter().find(|(_, f)| at(f.origin).distance(origin) <= REACH).map(|(n, _)| (id, n))
    }

    /// A drag from a grip of the adaptive instance selected moves that point over the plan, at its height; on release,
    /// `adaptive_move`.
    pub(crate) fn adaptive_grip_drag(&mut self, ui: &Ui, response: &Response, rect: Rect, v: &View, level: Id) {
        if self.adaptive_gripped().is_none() {
            self.adaptive_grip = None;
            return;
        }
        if response.drag_started_by(PointerButton::Primary)
            && let Some(o) = ui.input(|i| i.pointer.press_origin())
        {
            self.adaptive_grip = self.adaptive_grip_at(v, rect, o);
        }
        let Some((id, n)) = self.adaptive_grip else { return };
        if response.drag_stopped() {
            self.adaptive_grip = None;
            let m = std::sync::Arc::clone(&self.session.model);
            let Some(Element::Component(c)) = m.elements.get(id) else { return };
            let Some(z) = m.adaptive_points(c).into_iter().find(|(k, _)| *k == n).map(|(_, f)| f.origin[2]) else { return };
            if !self.canvas.quick()
                && let Some(q) = ui.input(|i| i.pointer.latest_pos())
            {
                let to = self.snap_point(&m, level, v, (q.x - rect.min.x, q.y - rect.min.y), &[], false);
                self.run("adaptive_move", json!({"id": id, "number": n, "to": [to.0, to.1, z]}));
            }
        }
    }

    /// The points clicked so far for an adaptive instance, numbered, and the grips of the one selected: the one held where
    /// the pointer is.
    pub(crate) fn adaptive_overlay(&self, ui: &Ui, rect: Rect, v: &View) {
        let p = ui.painter_at(rect);
        let at = |q: [f64; 3]| crate::canvas::pos(rect.min, v.px(P2(q[0], q[1])));
        let ink = pal().accent;
        for (k, q) in self.adaptive_clicks.iter().enumerate() {
            p.circle_filled(at(*q), 4.0, ink);
            p.text(at(*q) + vec2(6.0, -6.0), Align2::LEFT_BOTTOM, (k + 1).to_string(), FontId::proportional(13.0), ink);
        }
        let Some(id) = self.adaptive_gripped() else { return };
        let Some(Element::Component(c)) = self.session.model.elements.get(id) else { return };
        let held = ui.input(|i| i.pointer.latest_pos());
        for (n, f) in self.session.model.adaptive_points(c) {
            let q = match (self.adaptive_grip, held) {
                (Some((g, k)), Some(now)) if g == id && k == n => now,
                _ => at(f.origin),
            };
            let r = Rect::from_center_size(q, vec2(9.0, 9.0));
            p.rect_filled(r, 1.0, pal().surface);
            p.rect_stroke(r, 1.0, Stroke::new(1.5, ink), StrokeKind::Middle);
            p.text(q + vec2(7.0, -7.0), Align2::LEFT_BOTTOM, n.to_string(), FontId::proportional(12.0), ink);
        }
    }
}
