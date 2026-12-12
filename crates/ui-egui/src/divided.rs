//! Divided surfaces in the window, as Revit's: Divide Surface on the Massing tab lays a grid on each side face of the masses
//! selected; with one selected, Nodes on the Modify tab shows its nodes, which an adaptive component's points snap to in the
//! 3D view (`adaptive_place`'s `hosts`), each standing square to the face; with an adaptive component on nodes selected,
//! Repeat fills the grid with copies of it (`repeat`). The core's `adaptive::divided` holds the rest.
use bimcraft_core::adaptive::Frame;
use bimcraft_core::adaptive::divided::{self, CATEGORY};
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

/// The nodes shown on the faces that face camera `cam`: those behind a mass are hidden by it.
fn seen(m: &Model, cam: &Camera) -> Vec<(Id, u32, u32, P3)> {
    let facing = |f: &Frame| {
        let t = cam.toward(f.origin);
        f.z[0] * t[0] + f.z[1] * t[1] + f.z[2] * t[2] > 0.0
    };
    divided::shown_nodes(m).into_iter().filter(|(.., f)| facing(f)).map(|(id, u, v, f)| (id, u, v, f.origin)).collect()
}

/// The node shown nearest pixel `at` within [`REACH`], on a face toward camera `cam`: where it is, and its surface and
/// numbers.
pub(crate) fn node_at(m: &Model, cam: &Camera, screen: &dyn Fn(P3) -> Pos2, at: Pos2) -> Option<(P3, (Id, u32, u32))> {
    seen(m, cam)
        .into_iter()
        .map(|(id, u, v, q)| (q, (id, u, v), screen(q)))
        .filter(|(_, _, s)| s.is_finite())
        .map(|(q, n, s)| (q, n, s.distance(at)))
        .filter(|(_, _, d)| *d <= REACH)
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(q, n, _)| (q, n))
}

/// The level a component goes on whose points are put on divided surface `surface`'s nodes: its mass's.
pub(crate) fn node_level(m: &Model, surface: Id) -> Option<Id> {
    let Some(Element::DividedSurface(d)) = m.elements.get(surface) else { return None };
    let Some(Element::Mass(ms)) = m.elements.get(d.mass) else { return None };
    m.elements.id(ms.level)
}

/// The nodes shown on the faces toward camera `cam`, as small dots, and the one under the pointer ringed while an adaptive
/// component's points are placed.
pub(crate) fn paint_nodes(p: &Painter, m: &Model, cam: &Camera, screen: &dyn Fn(P3) -> Pos2, hover: Option<Pos2>, placing: bool) {
    let ink = pal().accent;
    let shown = seen(m, cam);
    if shown.is_empty() {
        return;
    }
    for (.., q) in &shown {
        let s = screen(*q);
        if s.is_finite() {
            p.circle_filled(s, 2.5, ink);
        }
    }
    if placing
        && let Some(at) = hover
        && let Some((q, _)) = node_at(m, cam, screen, at)
    {
        p.circle_stroke(screen(q), 6.0, Stroke::new(2.0, ink));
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

    /// Divide Surface: each side face of the masses selected that no surface divides yet.
    fn divide_surfaces(&mut self) {
        let m = std::sync::Arc::clone(&self.session.model);
        let masses: Vec<Id> =
            self.selection.iter().copied().filter(|id| matches!(m.elements.get(id), Some(Element::Mass(_)))).collect();
        if masses.is_empty() {
            self.status = Status { text: t("Select a mass first.").into(), error: true };
            return;
        }
        let mut made = 0;
        for mass in masses {
            let Some(Element::Mass(ms)) = m.elements.get(mass) else { continue };
            let guid = m.guid(mass);
            let taken: Vec<usize> = m
                .rare(CATEGORY)
                .into_iter()
                .filter_map(|id| match m.elements.get(id) {
                    Some(Element::DividedSurface(d)) if d.mass == guid => Some(d.face),
                    _ => None,
                })
                .collect();
            let faces: Vec<usize> = (0..ms.footprint().len()).filter(|f| !taken.contains(f)).collect();
            if faces.is_empty() {
                continue;
            }
            if let Some(r) = self.run("divide_surface", json!({"mass": mass, "faces": faces})) {
                made += r["ids"].as_array().map_or(0, Vec::len);
            }
        }
        if made == 0 && !self.status.error {
            self.status = Status { text: t("Every side face of the selected masses is divided already.").into(), error: false };
        }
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
