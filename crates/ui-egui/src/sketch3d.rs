//! Sketch mode in the 3D view, as Revit's Edit Boundary there: a floor, ceiling, roof or shaft selected in 3D is sketched
//! where it is, its lines drawn over the picture on the element's own plane (`Model::sketch_plane`); a new one is sketched on the
//! view's work plane (`workplane.rs`). Modify picks a line
//! where it shows and drags a picked line's end over the plane; the Draw panel's shapes, Pick Walls and the sketch's Modify
//! tools click points on it, snapped as in its level's plan. Any other drag still turns the view. The sketch belongs to the
//! 3D view as one begun in a plan belongs to the plan (`BimApp::sketch_plan`).

use bimcraft_i18n::msg;

use bimcraft_core::geom::P2;
use bimcraft_core::model::{Element, Id, Model};
use bimcraft_core::snap::{self, Reach};
use bimcraft_core::view3d::Camera;
use bimcraft_core::walls;
use bimcraft_core::workplane::{self, Frame};
use egui::{PointerButton, Pos2, Rect, Response, Shape, Stroke, Ui, vec2};

use crate::canvas::{PICK, SNAP, click_modifiers};
use crate::sketch::{Drag, Of, Sketch, picked_face};
use crate::style::pal;
use crate::{BimApp, Sheet, Status, Tool, draw};

/// How near a grip, in points, a press takes it.
const GRIP: f32 = 8.0;

impl Surface {
    /// Wall `id`'s face for Edit Profile: along it from its start, up from its base, as a roof's profile is drawn on its line.
    pub(crate) fn of_wall(m: &Model, id: Id) -> Option<Surface> {
        let w = m.wall(id)?;
        let u = (w.end - w.start).unit();
        (u.length() > 0.5).then(|| Surface::Profile(Frame { origin: [w.start.0, w.start.1, m.own_base(w)], normal: [u.1, -u.0, 0.0] }))
    }

    /// The sketch's point `q` in the model.
    pub(crate) fn world(&self, q: P2) -> [f64; 3] {
        match self {
            Surface::Plan(p) => [q.0, q.1, p.at(q)],
            Surface::Profile(frame) => frame.point(q),
            Surface::Survey(chart) => chart.point(q),
        }
    }
}

/// The sketch's plane as a view shows it (the 3D view, or a section or an elevation looking at a wall): the camera, where the
/// view is on screen and the pixels a point holds, and the face the lines lie on.
#[derive(Clone, Debug)]
pub(crate) struct Plane {
    pub cam: Camera,
    pub rect: Rect,
    pub ppp: f32,
    pub surface: Surface,
}

#[derive(Clone, Debug)]
pub(crate) enum Surface {
    Survey(std::sync::Arc<bimcraft_core::face::Chart>),
    Plan(walls::Plane),
    Profile(Frame),
}

impl Plane {
    /// Where point `q` of the plane shows on screen.
    pub fn screen(&self, q: P2) -> Pos2 {
        self.project(self.surface.world(q))
    }

    fn path(&self, points: Vec<P2>) -> Vec<Pos2> {
        self.path_with(points, &self.cam.projection())
    }

    fn path_with(&self, points: Vec<P2>, project: &impl Fn([f64; 3]) -> (f64, f64, f64)) -> Vec<Pos2> {
        let screen = |world| {
            let (x, y, _) = project(world);
            self.screen_pixel(x, y)
        };
        if let Surface::Survey(chart) = &self.surface {
            return chart.lift_path(&points, 100.0).into_iter().map(screen).collect();
        }
        points.into_iter().map(|q| screen(self.surface.world(q))).collect()
    }

    fn project(&self, world: [f64; 3]) -> Pos2 {
        let (x, y, _) = self.cam.project(world);
        self.screen_pixel(x, y)
    }

    fn screen_pixel(&self, x: f64, y: f64) -> Pos2 {
        self.rect.min + vec2(x as f32 / self.ppp, y as f32 / self.ppp)
    }

    /// The screen position and whether a press there would land back on this grip.
    fn grip(&self, q: P2) -> (Pos2, bool) {
        let world = self.surface.world(q);
        let (x, y, depth) = self.cam.project(world);
        let screen = self.screen_pixel(x, y);
        let Surface::Survey(chart) = &self.surface else { return (screen, true) };
        let visible = depth.is_finite()
            && crate::survey_face::facing(&self.cam, world, chart.normal(q))
            && crate::survey_face::at(chart, &self.cam, (x, y)).is_some_and(|back| {
                // A column's grip may lie a full turn from the cursor's chart coordinates, at the same model point.
                let gap_sq = world.into_iter().zip(chart.point(back)).map(|(a, b)| (a - b).powi(2)).sum::<f64>();
                gap_sq <= 1e-8
            });
        (screen, visible)
    }

    /// The plane's point under `at` on screen; none where the view is edge-on to it.
    pub fn at(&self, at: Pos2) -> Option<P2> {
        let px = (f64::from((at.x - self.rect.min.x) * self.ppp), f64::from((at.y - self.rect.min.y) * self.ppp));
        match self.surface {
            Surface::Survey(ref chart) => crate::survey_face::at(chart, &self.cam, px),
            Surface::Plan(p) => self.cam.on_slope(px, p).map(|p| P2(p[0], p[1])),
            Surface::Profile(frame) => self.cam.on(px, frame.origin, frame.normal).map(|p| frame.coordinates(p)),
        }
        .filter(|p| p.0.is_finite() && p.1.is_finite())
    }

    /// The mm `points` on screen span, as the view is scaled: a reach on the plane, foreshortening aside.
    pub fn mm(&self, points: f64) -> f64 {
        points * f64::from(self.ppp) / self.cam.scale.max(1e-12)
    }

    /// The line of `sk` that shows nearest `at`, within `PICK` points of it.
    fn line_at(&self, sk: &Sketch, at: Pos2) -> Option<usize> {
        sk.lines
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let shown = self.path(l.points());
                (i, shown.windows(2).map(|w| to_segment(at, w[0], w[1])).fold(f32::INFINITY, f32::min))
            })
            .filter(|(_, d)| *d <= PICK)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// The end of a picked line of `sk` that shows within `GRIP` points of `at`: a grip.
    fn grip_at(&self, sk: &Sketch, at: Pos2) -> Option<P2> {
        sk.picked
            .iter()
            .filter_map(|&i| sk.lines.get(i))
            .flat_map(|l| l.curve.handles())
            .map(|q| (q, self.screen(q).distance(at)))
            .filter(|(q, d)| *d <= GRIP && self.grip(*q).1)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(q, _)| q)
    }
}

/// Whether the segment from `a` to `b` crosses an edge of `r`.
fn crosses(r: Rect, a: Pos2, b: Pos2) -> bool {
    let p2 = |q: Pos2| P2(f64::from(q.x), f64::from(q.y));
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(p2);
    let (a, b) = (p2(a), p2(b));
    bimcraft_core::geom::ring_edges(&corners).any(|(c, d)| {
        bimcraft_core::geom::line_intersection(a, b, c, d).is_some_and(|x| {
            let on = |p: P2, q: P2| bimcraft_core::geom::dist_to_segment(x, p, q) <= 1e-6 * p.dist(q).max(1.0);
            on(a, b) && on(c, d)
        })
    })
}

/// How far `p` is from the segment from `a` to `b`, on screen.
pub(crate) fn to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}

impl BimApp {
    /// The plane the sketch lies on while it is sketched in the 3D view: an Edit Boundary begun there, of what still has a
    /// plane, or a new one on the work plane it began on.
    pub(crate) fn sketch_surface(&self) -> Option<Surface> {
        self.sketch_face_in(Sheet::View3D)
    }

    /// The surface a sketch begun in `sheet` lies on: Edit Profile's, a wall's face, in a section or an elevation too.
    pub(crate) fn sketch_face_in(&self, sheet: Sheet) -> Option<Surface> {
        let sk = self.sketch.as_ref().filter(|sk| sk.plan == sheet)?;
        match sk.of {
            Of::Survey { host, face, .. } => self.session.model.face_chart(host, face).map(|chart| Surface::Survey(chart.into())),
            Of::FaceLinework { host, face, .. } => {
                self.session.model.face_chart(host, face).map(|chart| Surface::Survey(chart.developed().into()))
            }
            Of::Profile(id) => Surface::of_wall(&self.session.model, id),
            _ if sheet != Sheet::View3D => None,
            Of::Edit(id) => self.session.model.sketch_plane(id).map(Surface::Plan),
            Of::RoofProfile(id) => workplane::roof_profile(&self.session.model, id).map(Surface::Profile),
            _ => sk.surface.map(Surface::Plan),
        }
    }

    /// Where a point picked at `raw` on the plane lands, with the points `from` already picked: on what the sketch's level's
    /// plan has there or the sketch's own lines, as Manage > Snaps says. `square` keeps the step from the last horizontal or
    /// vertical.
    fn snap3(&self, m: &Model, plane: &Plane, mut raw: P2, from: &[P2], square: bool) -> P2 {
        let Some(sk) = &self.sketch else { return raw };
        // At a round column's seam, continue the line on the same turn of the surface.
        if let Surface::Survey(chart) = &plane.surface
            && let Some(period) = chart.period()
            && let Some(anchor) = from.last().copied().or_else(|| sk.lines.first().map(|l| l.curve.start()))
        {
            raw.0 += ((anchor.0 - raw.0) / period).round() * period;
        }
        let reach = Reach { point: plane.mm(SNAP), line: plane.mm(f64::from(PICK)) };
        // A wall's profile, in its face's own axes: onto the sketch's lines (their ends, middles, crossings, the nearest point
        // of one), the wall's base and ends and the levels across it, with the plan's switches and Shift's square step.
        let on_lines = |traces: &[(P2, P2)]| {
            let curves: Vec<bimcraft_core::curves::Curve> = sk.lines.iter().map(|l| l.curve.clone()).collect();
            snap::among(traces, &[], &curves, raw, reach, from, square, &self.snaps_now()).at
        };
        if let Of::Profile(id) = sk.of {
            return on_lines(&crate::profile::traces(m, id));
        }
        if let Surface::Survey(chart) = &plane.surface {
            let edges: Vec<_> = chart.outline.iter().chain(&chart.openings).flat_map(|r| bimcraft_core::geom::ring_edges(r)).collect();
            return on_lines(&edges);
        }
        if matches!(sk.of, Of::RoofProfile(_)) {
            return on_lines(&[]);
        }
        let (level, editing) = match sk.of {
            Of::Edit(id) => (m.elements.get(id).and_then(|e| m.level_of(e)).and_then(|g| m.elements.id(g)), Some(id)),
            Of::Floor(level) | Of::Ceiling(level) | Of::Roof(level) | Of::Shaft(level) | Of::Ramp(level) => (Some(level), None),
            Of::RampEdit(id) => (m.elements.get(id).and_then(|e| m.level_of(e)).and_then(|g| m.elements.id(g)), Some(id)),
            Of::Survey { .. } | Of::FaceLinework { .. } | Of::Region { .. } | Of::Form { .. } | Of::Profile(_) | Of::RoofProfile(_) => {
                (None, None)
            }
        };
        let Some(level) = level else { return on_lines(&[]) };
        let sketch = snap::Sketch { view: level, lines: &sk.lines, editing };
        snap::in_sketch(m, sketch, raw, reach, from, square, &self.snaps_now()).at
    }

    /// A grip on a round column stays on its own turn, even when the first outline vertex is on the other side.
    fn snapped_grip(&self, m: &Model, plane: &Plane, raw: P2, from: P2) -> P2 {
        let anchor = match &plane.surface {
            Surface::Survey(chart) if chart.period().is_some() => std::slice::from_ref(&from),
            _ => &[],
        };
        self.snap3(m, plane, raw, anchor, false)
    }

    /// The points the shape in hand has picked, that the next one snaps from.
    fn sketch_from(&self) -> Vec<P2> {
        match &self.tool {
            Tool::SketchLine(chain) if self.shape() == draw::Shape::Line || chain.len() < 2 => chain.clone(),
            _ => Vec::new(),
        }
    }

    /// Before the view turns: a primary drag in Modify from a picked line's end holds that grip, not the camera. True while
    /// one is held.
    pub(crate) fn sketch3d_grab(&mut self, ui: &Ui, response: &Response, plane: Option<Plane>) -> bool {
        let Some(plane) = plane else { return false };
        if self.tool != Tool::Modify {
            return false;
        }
        let Some(sk) = &mut self.sketch else { return false };
        if response.drag_started_by(PointerButton::Primary)
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            sk.drag = plane.grip_at(sk, origin).map(Drag::Grip);
        }
        sk.drag.is_some()
    }

    /// The sketch over the 3D view's picture, and what the hand does to it: a held grip let go moves the ends there; a click
    /// (`click`, with the element `under` it, for Pick Walls and Pick Lines) picks a line in Modify, or is the next point of
    /// the tool in hand.
    pub(crate) fn sketch3d(
        &mut self,
        ui: &Ui,
        response: &Response,
        p: &egui::Painter,
        plane: Plane,
        click: Option<Pos2>,
        under: Option<Id>,
    ) {
        let m = std::sync::Arc::clone(&self.session.model);
        let (hover, latest, shift) =
            ui.input(|i| (i.pointer.hover_pos().filter(|_| response.hovered()), i.pointer.latest_pos(), i.modifiers.shift));
        // A held grip let go: every end there moves to where it went, snapped; a quick one was a click, and moves nothing.
        if response.drag_stopped()
            && let Some(Drag::Grip(from)) = self.sketch.as_mut().and_then(|sk| sk.drag.take())
            && !self.canvas.quick()
            && plane.grip(from).1
            && let Some(raw) = latest.and_then(|at| plane.at(at))
        {
            let to = self.snapped_grip(&m, &plane, raw, from);
            if let Some(sk) = &mut self.sketch {
                sk.move_end(from, to);
            }
        }
        if let Some(at) = click {
            self.sketch3d_click(&m, &plane, at, under, click_modifiers(ui));
        }
        let Some(sk) = &self.sketch else { return };
        let picking = matches!(self.tool, Tool::Modify | Tool::Trim(_) | Tool::TrimTo { .. }) && sk.drag.is_none();
        let over = hover.filter(|_| picking).and_then(|at| plane.line_at(sk, at));
        // The snapped cursor is for a grip being dragged and for what a sketch tool shows.
        let wanted = match sk.drag {
            Some(Drag::Grip(from)) => plane.grip(from).1,
            Some(Drag::Box(_)) => true,
            None => {
                matches!(self.tool, Tool::SketchLine(_) | Tool::SketchPick) || !self.passive && matches!(self.tool, Tool::PlaceFaceDxf(_))
            }
        };
        let cursor = hover.filter(|_| wanted).and_then(|at| plane.at(at)).map(|raw| match sk.drag {
            Some(Drag::Grip(from)) => self.snapped_grip(&m, &plane, raw, from),
            _ => self.snap3(&m, &plane, raw, &self.sketch_from(), shift),
        });
        // The walls picked for Walls' Outline, under the sketch's lines: the contour must stay over a wall's face.
        if self.outline_pending {
            for id in &self.outline_walls {
                let ring: Vec<Pos2> = walls::outline(&m, *id).into_iter().map(|q| plane.screen(q)).collect();
                if ring.len() >= 2 {
                    p.add(Shape::closed_line(ring, Stroke::new(2.5, pal().accent)));
                }
            }
        }
        sk.paint_on(p, |q| plane.grip(q), |path| plane.path(path), over, cursor, &self.sketch_lit());
        // Pick Lines: the picked line beside the one under the pointer, by the Options Bar's Offset.
        if matches!(self.tool, Tool::SketchLine(_))
            && self.shape() == draw::Shape::PickLines
            && let (Some(id), Some(at)) = (under, hover)
            && let Some(raw) = plane.at(at)
            && let Some(c) = self.picked_curve_at(id, raw)
        {
            p.add(Shape::line(c.points().into_iter().map(|q| plane.screen(q)).collect(), Stroke::new(2.0, pal().accent)));
        }
        // Pick Walls' line on the face of the wall under the pointer, its offset and side as the Options Bar has them.
        if matches!(self.tool, Tool::SketchPick)
            && let (Some(id), Some(at)) = (under, hover)
            && let Some(w) = m.wall(id)
            && let Some(raw) = plane.at(at)
            && let Some(offset) = (match self.pick_offset.trim() {
                "" => Some(0.0),
                text => m.units.parse(text),
            })
        {
            let mut face = picked_face(&m, id, w, raw, &sk.picks, self.pick_core, self.pick_flip);
            if face.is_core() && walls::core_faces(&m, w).is_none() {
                face = face.with_core(false);
            }
            if let Some(line) = walls::face_line(&m, id, face, offset) {
                p.add(Shape::line(line.points().into_iter().map(|q| plane.screen(q)).collect(), Stroke::new(2.0, pal().accent)));
            }
        }
        // The walls picked for Walls' Outline are lit under the sketch's lines above.
        if let (Tool::SketchLine(chain), Some(c)) = (&self.tool, cursor) {
            let stroke = Stroke::new(2.0, pal().accent);
            for line in self.sketch3d_preview(c) {
                p.add(Shape::line(plane.path(line), stroke));
            }
            p.circle_stroke(plane.screen(c), 4.0, Stroke::new(1.5, pal().accent));
            // How long the line to come is, as the plan says it.
            if let (Some(last), draw::Shape::Line | draw::Shape::Polyline) = (chain.last(), self.shape()) {
                let text = m.with_unit(last.dist(c));
                crate::canvas::tag(p, plane.screen(c) + vec2(12.0, -12.0), egui::Align2::LEFT_BOTTOM, text);
            }
        }
        if let (Tool::PlaceFaceDxf(placement), Surface::Survey(chart), Some(anchor)) = (&self.tool, &plane.surface, cursor)
            && let Ok((curves, _)) = placement.place(chart, anchor)
        {
            let stroke = Stroke::new(2.0, pal().accent);
            let project = plane.cam.projection();
            let shapes: Vec<_> = curves.into_iter().map(|curve| Shape::line(plane.path_with(curve.points(), &project), stroke)).collect();
            p.extend(shapes);
            p.circle_stroke(plane.screen(anchor), 4.0, Stroke::new(1.5, pal().accent));
        }
    }

    /// A selection box from `a` to `b` on screen while sketching: the lines it picks, wholly inside it from the left, touching
    /// it too from the right. Ctrl adds them, Shift takes them away.
    pub(crate) fn sketch3d_box(&mut self, plane: &Plane, a: Pos2, b: Pos2, mods: egui::Modifiers) {
        let r = Rect::from_two_pos(a, b);
        let crossing = b.x < a.x;
        if self.outline_pending && (mods.ctrl || mods.command) {
            let model = &self.session.model;
            let found: Vec<Id> = model
                .elements
                .iter()
                .filter(|(_, e)| matches!(e, Element::Wall(_)))
                .filter(|(id, _)| {
                    let shown: Vec<Pos2> = walls::outline(model, **id).into_iter().map(|q| plane.screen(q)).collect();
                    match crossing {
                        false => !shown.is_empty() && shown.iter().all(|q| r.contains(*q)),
                        true => shown.iter().any(|q| r.contains(*q)) || shown.windows(2).any(|w| crosses(r, w[0], w[1])),
                    }
                })
                .map(|(&id, _)| id)
                .collect();
            if mods.shift {
                for id in found {
                    self.outline_walls.remove(&id);
                }
            } else if mods.command {
                self.outline_walls.extend(found);
            } else {
                self.outline_walls = found.into_iter().collect();
            }
            self.sync_outline_selection();
            return;
        }
        if self.outline_pending {
            self.outline_walls.clear();
            self.selection.clear();
        }
        let Some(sk) = &mut self.sketch else { return };
        let found: Vec<usize> = sk
            .lines
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                let shown = plane.path(l.points());
                match crossing {
                    false => shown.iter().all(|q| r.contains(*q)),
                    true => shown.iter().any(|q| r.contains(*q)) || shown.windows(2).any(|w| crosses(r, w[0], w[1])),
                }
            })
            .map(|(i, _)| i)
            .collect();
        if mods.shift {
            sk.picked.retain(|i| !found.contains(i));
        } else {
            if !(mods.command || mods.ctrl) {
                sk.picked.clear();
            }
            sk.picked.extend(found);
        }
    }

    /// What the shape in hand would draw with its next point at `cursor`, as lines over the plan: Line's and Polyline's from
    /// the points clicked so far (the plan draws those itself), the other shapes' as `shape_preview` has them.
    pub(crate) fn sketch3d_preview(&self, cursor: P2) -> Vec<Vec<P2>> {
        let Tool::SketchLine(chain) = &self.tool else { return Vec::new() };
        match self.shape() {
            draw::Shape::Line => chain
                .last()
                .map(|last| {
                    let [a, b] = draw::offset_line(*last, cursor, self.draw_options().offset);
                    vec![vec![a, b]]
                })
                .unwrap_or_default(),
            draw::Shape::Polyline if !chain.is_empty() => vec![chain.iter().copied().chain([cursor]).collect()],
            _ => self.shape_preview(cursor).iter().map(|c| c.points()).collect(),
        }
    }

    /// A click at `at` on screen while sketching in the 3D view, as the plan takes one at the point of the plane under it.
    fn sketch3d_click(&mut self, m: &Model, plane: &Plane, at: Pos2, under: Option<Id>, mods: egui::Modifiers) {
        let Some(raw) = plane.at(at) else {
            self.status =
                Status { text: crate::lang::t("The view is edge-on to the sketch's plane: turn it to pick on it.").into(), error: true };
            return;
        };
        if self.outline_pending && (mods.ctrl || mods.command) {
            match under {
                Some(id) if m.wall(id).is_some() => {
                    if !self.outline_walls.remove(&id) {
                        self.outline_walls.insert(id);
                    }
                }
                Some(_) => {}
                None => self.outline_walls.clear(),
            }
            self.sync_outline_selection();
            return;
        }
        if self.outline_pending {
            self.outline_walls.clear();
            self.selection.clear();
        }
        let reach = plane.mm(f64::from(PICK));
        match &self.tool {
            // Picked where it shows, as foreshortened as the view draws it.
            Tool::Modify => {
                let Some(sk) = &mut self.sketch else { return };
                let hit = plane.line_at(sk, at);
                if !(mods.shift || mods.command || mods.ctrl) {
                    sk.picked.clear();
                }
                if let Some(i) = hit
                    && !sk.picked.remove(&i)
                {
                    sk.picked.insert(i);
                }
            }
            Tool::SketchLine(_) | Tool::SketchPick => {
                let p = self.snap3(m, plane, raw, &self.sketch_from(), mods.shift);
                self.sketch_click(m, p, raw, reach, under, mods);
            }
            Tool::PlaceFaceDxf(placement) => {
                let Surface::Survey(chart) = &plane.surface else { return };
                if self.passive {
                    return;
                }
                let anchor = self.snap3(m, plane, raw, &self.sketch_from(), mods.shift);
                let placed = placement.place(chart, anchor);
                let Some(sk) = &mut self.sketch else { return };
                match placed.and_then(|(curves, skipped)| sk.add_dxf(curves).map(|()| skipped)) {
                    Ok(skipped) => {
                        self.status = Status { text: crate::cad::FaceDxfPlacement::notice(skipped).unwrap_or_default(), error: false };
                        self.tool = Tool::Modify;
                    }
                    Err(text) => self.status = Status { text, error: true },
                }
            }
            &Tool::Vertex { delete } => self.vertex_click(None, raw, reach, delete),
            Tool::Split | Tool::Trim(_) | Tool::TrimTo { .. } | Tool::Offset => {
                let p = self.snap3(m, plane, raw, &[], false);
                self.sketch_modify(p, raw, reach);
            }
            Tool::Align(_) => {
                self.status = Status { text: crate::lang::t(ALIGN).into(), error: true };
            }
            _ => {}
        }
    }
}

const ALIGN: &str = msg!("Align lines up with what a plan shows: in the 3D view, drag a line's end or draw it again.");

#[cfg(test)]
mod tests {
    use super::*;
    use bimcraft_core::engine::Session;
    use bimcraft_core::face::FaceId;
    use bimcraft_core::sketch::SketchLine;
    use serde_json::json;

    #[test]
    fn grips_on_the_back_of_a_round_column_cannot_be_grabbed() {
        let mut session = Session::new();
        let made = session.execute("column", &json!({"type": "Round 300", "at": [0, 0], "height": 2500})).unwrap();
        let id = made["id"].as_u64().or_else(|| made["ids"][0].as_u64()).unwrap();
        let host = session.model.guid(id);
        let face = FaceId::Side(0);
        let chart = session.model.face_chart(host, face).unwrap();
        let east = chart.uv([150.0, 0.0, 1000.0]) + P2(chart.period().unwrap(), 0.0);
        let west = chart.uv([-150.0, 0.0, 1500.0]);
        let lines = [east, west].map(|q| SketchLine::new(q, q + P2(0.0, 200.0)));
        let mut app = BimApp::new(session);
        app.start_sketch(Of::Survey { host, face, edit: None }, lines.into());
        let sketch = app.sketch.as_mut().unwrap();
        sketch.picked.extend([0, 1]);

        let cam = Camera { azimuth: 0.0, elevation: 0.0, scale: 0.2, target: [0.0, 0.0, 1250.0], width: 800, height: 600, lens: None };
        let rect = Rect::from_min_size(egui::pos2(40.0, 80.0), vec2(400.0, 300.0));
        let mut plane = Plane { cam, rect, ppp: 2.0, surface: Surface::Survey(chart.into()) };
        assert_eq!(plane.grip_at(sketch, plane.screen(east)), Some(east));
        assert_eq!(plane.grip_at(sketch, plane.screen(west)), None);

        plane.cam.azimuth = 180.0;
        assert_eq!(plane.grip_at(sketch, plane.screen(east)), None);
        assert_eq!(plane.grip_at(sketch, plane.screen(west)), Some(west));
    }
}
