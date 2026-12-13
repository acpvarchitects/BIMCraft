//! Divided surfaces in the window, as Revit's: Divide Surface on the Massing tab lays a grid on each side face of the masses
//! selected; with one selected, Nodes on the Modify tab shows its nodes, which an adaptive component's points snap to in the
//! 3D view (`adaptive_place`'s `hosts`), each standing square to the face; with an adaptive component on nodes selected,
//! Repeat fills the grid with copies of it (`repeat`). The core's `adaptive::divided` holds the rest.
use bimcraft_core::adaptive::Frame;
use bimcraft_core::adaptive::divided::{self, CATEGORY};
use bimcraft_core::graphics::Look;
use bimcraft_core::model::{Element, Id, Model};
use bimcraft_core::view3d::{Camera, P3};
use bimcraft_i18n::msg;
use egui::{Painter, Pos2, Stroke, Ui};
use serde_json::json;

use crate::lang::{t, tf};
use crate::ribbon::panel;
use crate::style::pal;
use crate::{BimApp, Status, Tool, big_button, icons::Icon};

/// How near, px, a click must be to a node to put a point on it.
pub(crate) const REACH: f32 = 10.0;

/// How far, mm, what the picture shows at a node's pixel must stand in front of the node to hide it, when it isn't the node's
/// own face as the view draws it ([`divided::shows_own_face`]), which may stand further off a twisted face's nodes.
const HIDDEN_BY: f64 = 50.0;

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// What the picture shows at a pixel: the element, and the point of it there.
pub(crate) type Drawn<'a> = dyn Fn(Pos2) -> Option<(Id, P3)> + 'a;

/// The nodes shown on the faces that face camera `cam` (those behind their own mass are hidden by it), of the divided
/// surfaces view `look` draws, inside its section box.
fn seen(m: &Model, cam: &Camera, look: &Look) -> Vec<(Id, u32, u32, P3)> {
    let facing = |f: &Frame| dot(f.z, cam.toward(f.origin)) > 0.0;
    let boxed = |q: P3| look.section_box().is_none_or(|(lo, hi)| (0..3).all(|k| lo[k] - 1.0 <= q[k] && q[k] <= hi[k] + 1.0));
    divided::shown_nodes(m)
        .into_iter()
        .filter(|(id, .., f)| look.shows(*id) && facing(f) && boxed(f.origin))
        .map(|(id, u, v, f)| (id, u, v, f.origin))
        .collect()
}

/// Whether node (`u`, `v`) of divided surface `surface`, at `q`, is hidden by what the picture shows at its pixel (`drawn`):
/// something nearer camera `cam` than it, but the node's own face as the view draws it (the strips a twisted face is drawn in
/// stand off its nodes) and an adaptive component, a panel already on the nodes, beside which another's point may still go.
fn hidden(m: &Model, cam: &Camera, drawn: Option<(Id, P3)>, (surface, u, v): (Id, u32, u32), q: P3) -> bool {
    let Some((id, at)) = drawn else { return false };
    let toward = cam.toward(q);
    let length = dot(toward, toward).sqrt();
    length > 0.0
        && dot([at[0] - q[0], at[1] - q[1], at[2] - q[2]], toward) / length > HIDDEN_BY
        && !divided::shows_own_face(m, surface, u, v, cam, at)
        && !matches!(m.elements.get(id), Some(Element::Component(c)) if c.adaptive.is_some())
}

/// The level a component goes on whose points are put on divided surface `surface`'s nodes: its mass's.
pub(crate) fn node_level(m: &Model, surface: Id) -> Option<Id> {
    let Some(Element::DividedSurface(d)) = m.elements.get(surface) else { return None };
    let Some(Element::Mass(ms)) = m.elements.get(d.mass) else { return None };
    m.elements.id(ms.level)
}

/// The nodes a 3D view shows in a frame ([`seen`], worked out once for the frame), where a point is on its screen, and what its
/// picture shows at a pixel.
pub(crate) struct Nodes<'a> {
    shown: Vec<(Id, u32, u32, P3)>,
    screen: &'a dyn Fn(P3) -> Pos2,
    drawn: &'a Drawn<'a>,
}

impl<'a> Nodes<'a> {
    /// The nodes view `look` shows through camera `cam`.
    pub(crate) fn new(m: &Model, cam: &Camera, look: &Look, screen: &'a dyn Fn(P3) -> Pos2, drawn: &'a Drawn<'a>) -> Self {
        Nodes { shown: seen(m, cam, look), screen, drawn }
    }

    /// The node shown nearest pixel `at` within [`REACH`], and not hidden by what the picture shows in front of it: where it
    /// is, and its surface and numbers.
    pub(crate) fn at(&self, m: &Model, cam: &Camera, at: Pos2) -> Option<(P3, (Id, u32, u32))> {
        self.shown
            .iter()
            .map(|&(id, u, v, q)| (q, (id, u, v), (self.screen)(q)))
            .filter(|(_, _, s)| s.is_finite())
            .map(|(q, n, s)| (q, n, s, s.distance(at)))
            .filter(|(.., d)| *d <= REACH)
            .filter(|(q, n, s, _)| !hidden(m, cam, (self.drawn)(*s), *n, *q))
            .min_by(|a, b| a.3.total_cmp(&b.3))
            .map(|(q, n, ..)| (q, n))
    }
}

/// The nodes shown, as small dots, and the one under the pointer ringed while an adaptive component's points are placed.
pub(crate) fn paint_nodes(p: &Painter, m: &Model, cam: &Camera, n: &Nodes, hover: Option<Pos2>, placing: bool) {
    let ink = pal().accent;
    for (.., q) in &n.shown {
        let s = (n.screen)(*q);
        if s.is_finite() {
            p.circle_filled(s, 2.5, ink);
        }
    }
    if placing
        && let Some(at) = hover
        && let Some((q, _)) = n.at(m, cam, at)
    {
        p.circle_stroke((n.screen)(q), 6.0, Stroke::new(2.0, ink));
    }
}

impl BimApp {
    /// The divided surface selected, when one is all that is.
    pub(crate) fn selected_surface(&self) -> Option<Id> {
        match self.selection.as_slice() {
            &[id] if matches!(self.session.model.elements.get(id), Some(Element::DividedSurface(_))) => Some(id),
            _ => None,
        }
    }

    /// The adaptive component selected, when one is all that is and its points all stand on nodes: what Repeat repeats.
    fn repeatable(&self) -> Option<Id> {
        let m = &self.session.model;
        match self.selection.as_slice() {
            &[id] => match m.elements.get(id) {
                Some(Element::Component(c)) => {
                    let placement = m.adaptive_placement(c)?;
                    let all = !placement.hosts.is_empty() && placement.frames.keys().all(|n| placement.hosts.contains_key(n));
                    all.then_some(id)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// The Massing tab's Divide panel: Divide Surface on the side faces of the masses selected that aren't divided yet.
    pub(crate) fn divide_panel(&mut self, ui: &mut Ui, selected: bool) {
        panel(ui, msg!("Divide"), |ui| {
            ui.add_enabled_ui(selected, |ui| {
                let tip = msg!(
                    "Divide Surface: a grid of lines, ten by ten, on each side face of the selected masses; turn on its Nodes to snap an adaptive component's points to them in the 3D view"
                );
                if big_button(ui, Icon::BackgroundGrid, "Divide Surface", false, tip).clicked() {
                    self.divide_surfaces();
                }
            });
        });
    }

    /// Divide Surface: each side face of the masses selected that no surface divides yet, all of them one undo step.
    fn divide_surfaces(&mut self) {
        let m = std::sync::Arc::clone(&self.session.model);
        let masses: Vec<Id> = self.selection.iter().copied().filter(|id| matches!(m.elements.get(id), Some(Element::Mass(_)))).collect();
        if masses.is_empty() {
            self.status = Status { text: t("Select a mass first.").into(), error: true };
            return;
        }
        let mut runs = Vec::new();
        for mass in masses {
            let Some(Element::Mass(ms)) = m.elements.get(mass) else { continue };
            let guid = m.guid(mass);
            let n = ms.footprint().len();
            let taken: std::collections::BTreeSet<usize> = m
                .rare(CATEGORY)
                .into_iter()
                .filter_map(|id| match m.elements.get(id) {
                    Some(Element::DividedSurface(d)) if d.mass == guid => Some(divided::covered(d, n)),
                    _ => None,
                })
                .flatten()
                .collect();
            // Faces that turn gently into each other, a round mass's, are one surface; a box's each its own.
            for faces in divided::smooth_runs(ms, &taken) {
                let as_one = faces.len() > 1;
                runs.push(json!({"mass": mass, "faces": faces, "as_one": as_one}));
            }
        }
        if runs.is_empty() {
            self.status = Status { text: t("Every side face of the selected masses is divided already.").into(), error: false };
            return;
        }
        // One undo step, all or nothing: a run refused takes back the others and says why.
        self.run_all("Divide Surface", "divide_surface", runs);
    }

    /// The Modify tab's panels for what is selected: a divided surface's Nodes, an adaptive component on nodes' Repeat.
    pub(crate) fn divided_panels(&mut self, ui: &mut Ui) {
        if self.tool != Tool::Modify {
            return;
        }
        if let Some(id) = self.selected_surface() {
            let on = matches!(self.session.model.elements.get(id), Some(Element::DividedSurface(d)) if d.nodes);
            panel(ui, msg!("Surface Representation"), |ui| {
                let tip = msg!(
                    "Nodes: shows the divided surface's nodes, where its lines cross; an adaptive component's points snap to them in the 3D view"
                );
                if big_button(ui, Icon::Snaps, msg!("Nodes"), on, tip).clicked() {
                    self.run("modify", json!({"id": id, "nodes": !on}));
                }
            });
        }
        if let Some(id) = self.repeatable() {
            panel(ui, msg!("Divided Surface"), |ui| {
                let tip = msg!(
                    "Repeat: copies of the selected adaptive component on every set of nodes across the divided surface's grid that fits it"
                );
                if big_button(ui, Icon::RepeatingDetail, "Repeat", false, tip).clicked()
                    && let Some(r) = self.run("repeat", json!({"id": id}))
                {
                    let made = r["ids"].as_array().map_or(0, Vec::len);
                    self.status = Status { text: tf("Repeat: {} copies made.", &[&made.to_string()]), error: false };
                }
            });
        }
    }
}
