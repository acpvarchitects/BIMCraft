//! The wall's face editor: picks from the displayed 3D view, local coordinates in the model, and one command per edit.

use std::sync::{Arc, Weak};

use bimcraft_core::geom::{self, P2};
use bimcraft_core::model::{Element, Id, Model, Shape, ShapePoint, TOL, Wall};
use bimcraft_core::view3d::{Camera, P3, ShapeSnap};
use bimcraft_core::walls::fit_cloud::{DEFAULT_REACH, DEFAULT_SPACING};
use bimcraft_core::walls::shape::{
    self as wall_shape, Face, FaceShape, face_offset_at, face_outline, face_point, face_point_with_offset, face_triangles, face_uv,
    points_error,
};
use bimcraft_i18n::msg;
use egui::{Align, Button, ComboBox, Context, Grid, Key, Layout, Painter, Pos2, RichText, Stroke, TextEdit, Ui, Vec2, vec2};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::icons::Icon;
use crate::lang::{t, tf};
use crate::popup::{self, Modal};
use crate::shape::Sub;
use crate::style::pal;
use crate::{BimApp, Status, Tool, ribbon, small_button};

const FACES: [Face; 2] = [Face::Exterior, Face::Interior];
const REACH: f32 = 8.0;
const HANDLE_LENGTH: f32 = 24.0;
const FIT_FACE: &str = msg!("Fit Face to Point Cloud");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Point,
    Split(Option<(Face, P2)>),
    Modify(Option<Pick>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick {
    pub(crate) face: Face,
    pub(crate) sub: Option<Sub>,
}

impl Mode {
    pub(crate) fn prompt(self) -> &'static str {
        match self {
            Self::Point => msg!("Click a wall face to add a point at the specified offset."),
            Self::Split(None) => msg!("Click where the split line starts on the wall face."),
            Self::Split(Some(_)) => msg!("Click where the split line ends on the same wall face."),
            Self::Modify(_) => msg!("Click a point or split line to select it. Press Delete to remove it."),
        }
    }
}

pub(crate) fn face_named(name: &str) -> Option<Face> {
    FACES.into_iter().find(|f| f.name() == name)
}

fn face_label(face: Face) -> &'static str {
    match face {
        Face::Exterior => msg!("Exterior Face"),
        Face::Interior => msg!("Interior Face"),
    }
}

fn shape(wall: &Wall, face: Face) -> Option<&Shape> {
    wall.shape.face(face).as_ref()?.points()
}

/// One selected wall and one placed scan, with the last result tied to the model that produced it.
pub(crate) struct FitDialog {
    wall: Id,
    face: Face,
    cloud: Id,
    spacing: String,
    reach: String,
    report: Option<(Weak<Model>, FitReport)>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct FitReport {
    matched_points: u64,
    covered_cells: u64,
    total_cells: u64,
    coverage: f64,
    rms_mm: f64,
    max_mm: f64,
}

impl FitReport {
    fn show(&self, ui: &mut Ui, model: &Model) {
        ui.separator();
        ui.label(tf(
            "Coverage: {}% ({} of {} cells)",
            &[&format!("{:.1}", self.coverage * 100.0), &self.covered_cells.to_string(), &self.total_cells.to_string()],
        ));
        ui.label(tf("Matched points: {}", &[&self.matched_points.to_string()]));
        ui.label(tf("Deviation: RMS {} · Max {}", &[&model.with_unit(self.rms_mm), &model.with_unit(self.max_mm)]));
    }
}

fn first_placed_cloud(model: &Model) -> Option<Id> {
    model.lookup().rare("pointcloud").next()
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Grip {
    face: Face,
    at: P2,
    offset: bool,
}

impl Grip {
    pub(crate) fn point(self) -> (Face, P2) {
        (self.face, self.at)
    }
}

pub(crate) struct Preview {
    grip: Grip,
    at: P2,
    snapped: bool,
    error: Option<String>,
    guides: Vec<Vec<P3>>,
    pub(crate) shape: Shape,
}

fn head_on_offset(cam: &Camera, world: P3, from: (f64, f64), to: (f64, f64)) -> f64 {
    let (_, _, depth) = cam.project(world);
    let (a, b) = (cam.point_at(from, depth), cam.point_at(to, depth));
    let length = a.into_iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt();
    (from.1 - to.1).signum() * length
}

/// The point and split line marks of the selected wall, projected through the camera that drew it.
pub(crate) struct View<'a> {
    model: &'a Model,
    id: Id,
    wall: &'a Wall,
    faces: Vec<Face>,
    screen: &'a dyn Fn(P3) -> Pos2,
}

impl<'a> View<'a> {
    pub(crate) fn new(model: &'a Model, id: Id, screen: &'a dyn Fn(P3) -> Pos2) -> Option<Self> {
        let wall = model.wall(id)?;
        let faces = FACES.into_iter().filter(|&face| points_error(model, wall, face).is_none()).collect();
        Some(Self { model, id, wall, faces, screen })
    }

    fn at(&self, face: Face, q: P2) -> Pos2 {
        (self.screen)(face_point(self.model, self.wall, face, q))
    }

    pub(crate) fn can_edit(&self, face: Face) -> bool {
        self.faces.contains(&face)
    }

    fn at_offset(&self, face: Face, q: P2, z: f64) -> Pos2 {
        (self.screen)(face_point_with_offset(self.model, self.wall, face, q, z))
    }

    /// Screen direction of the outward normal, or an upward handle when the normal is foreshortened.
    fn normal_direction(&self, face: Face, point: &ShapePoint) -> Option<(Pos2, Vec2, bool)> {
        let at = self.at_offset(face, point.at, point.z);
        let outward = self.at_offset(face, point.at, point.z + 10.0) - at;
        let up = self.at_offset(face, point.at + P2(0.0, 10.0), point.z) - at;
        let foreshortened = outward.length() < (0.18 * up.length()).max(0.001);
        let direction = if foreshortened { vec2(0.0, -1.0) } else { outward.normalized() };
        (at.is_finite() && direction.is_finite()).then_some((at, direction, foreshortened))
    }

    fn normal_handle_for(&self, face: Face, point: &ShapePoint) -> Option<(Pos2, Pos2)> {
        let (at, direction, _) = self.normal_direction(face, point)?;
        Some((at, at + direction * HANDLE_LENGTH))
    }

    pub(crate) fn normal_handle(&self, face: Face, at: P2) -> Option<(Pos2, Pos2)> {
        let p = shape(self.wall, face)?.points.iter().find(|p| p.at == at)?;
        self.normal_handle_for(face, p)
    }

    pub(crate) fn grip(&self, mode: Mode, at: Pos2, visible: impl Fn(Face, Pos2) -> bool) -> Option<Grip> {
        let Mode::Modify(picked) = mode else { return None };
        if let Some(Pick { face, sub: Some(Sub::Point(q)) }) = picked
            && let Some((a, b)) = self.normal_handle(face, q)
            && at.distance(b) <= REACH
            && visible(face, a)
        {
            return Some(Grip { face, at: q, offset: true });
        }
        self.faces
            .iter()
            .copied()
            .filter_map(|face| Some((face, shape(self.wall, face)?)))
            .flat_map(|(face, s)| s.points.iter().map(move |p| (face, p)))
            .filter_map(|(face, p)| {
                let center = self.at_offset(face, p.at, p.z);
                let d = center.distance(at);
                (d <= REACH && visible(face, center)).then_some((d, Grip { face, at: p.at, offset: false }))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, grip)| grip)
    }

    /// Build the shape under the pointer without changing the model or the undo history.
    pub(crate) fn preview(
        &self,
        grip: Grip,
        cam: &Camera,
        origin: Pos2,
        pointer: Pos2,
        px: impl Fn(Pos2) -> (f64, f64),
    ) -> Option<Preview> {
        let face = grip.face;
        let original = shape(self.wall, face)?;
        let point = original.points.iter().find(|p| p.at == grip.at)?;
        let z = point.z;
        let world = face_point_with_offset(self.model, self.wall, face, grip.at, z);
        let normal = (self.wall.end - self.wall.start).unit().perp() * if face == Face::Exterior { 1.0 } else { -1.0 };
        let normal = [normal.0, normal.1, 0.0];
        let dot = |a: P3, b: P3| a.into_iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
        let delta = pointer - origin;
        let (at, snapped, shape) = if delta == Vec2::ZERO {
            (grip.at, false, original.clone())
        } else if grip.offset {
            let (anchor, direction, foreshortened) = self.normal_direction(face, point)?;
            let along = direction * delta.dot(direction);
            let by = if foreshortened {
                head_on_offset(cam, world, px(anchor), px(anchor + along))
            } else {
                // Intersect a plane containing the outward normal, turned toward the camera as far as it can be.
                let view = cam.toward(world);
                let axial = dot(view, normal);
                let plane = std::array::from_fn(|i| view[i] - normal[i] * axial);
                let start = cam.on(px(anchor), world, plane)?;
                let hit = cam.on(px(anchor + along), world, plane)?;
                dot(std::array::from_fn(|i| hit[i] - start[i]), normal)
            };
            let z = (z + by).is_finite().then_some(z + by)?;
            (grip.at, false, original.raised(grip.at, z))
        } else {
            // The plane follows the point's offset, so it remains under the same part of the cursor throughout the drag.
            let aim = self.at_offset(face, grip.at, z) + delta;
            let q = face_uv(self.model, self.wall, cam.on(px(aim), world, normal)?);
            if !q.is_finite() {
                return None;
            }
            let corner = nearest(face_outline(self.model, self.wall).into_iter().map(|q| (q, self.at_offset(face, q, z))), aim);
            let q = corner.unwrap_or(q);
            (q, corner.is_some(), original.moved(grip.at, q))
        };
        let mut guides = Vec::new();
        let mut error = None;
        if &shape != original {
            let mut wall = self.wall.clone();
            let smooth = wall.shape.face(face).as_ref().is_some_and(FaceShape::is_smooth);
            *wall.shape.face_mut(face) = Some(FaceShape::from_points(shape.clone(), smooth));
            let who = format!("wall {}", self.id);
            let validation = if smooth {
                wall_shape::checked_face_offsets(self.model, &who, &wall, face).map(Some)
            } else {
                wall_shape::check(self.model, &who, &wall).map(|()| None)
            };
            match validation {
                Err(reason) => error = Some(reason),
                Ok(offset) => {
                    // Follow the surface from the moved control to the neighboring controls of its
                    // constrained triangulation. A smooth edit samples each full guide between them.
                    if smooth {
                        *wall.shape.face_mut(face) = Some(FaceShape::from_points(shape.clone(), false));
                    }
                    let mut ends = Vec::new();
                    for (triangle, plane) in face_triangles(self.model, &wall, face) {
                        if triangle.iter().any(|q| q.dist(at) <= TOL) {
                            for q in triangle.into_iter().filter(|q| q.dist(at) > TOL) {
                                if !ends.iter().any(|(end, _)| *end == q) {
                                    ends.push((q, plane));
                                }
                            }
                        }
                    }
                    let steps = if smooth { 16 } else { 1 };
                    for (end, plane) in ends {
                        guides.push(
                            (0..=steps)
                                .map(|step| {
                                    let q = at + (end - at) * (f64::from(step) / f64::from(steps));
                                    let z = offset.as_ref().map_or_else(|| plane.at(q), |offset| offset(q));
                                    face_point_with_offset(self.model, &wall, face, q, z)
                                })
                                .collect(),
                        );
                    }
                }
            }
        }
        Some(Preview { grip, at, snapped, error, guides, shape })
    }

    fn at_vertex(&self, face: Face, shape: &Shape, q: P2) -> Pos2 {
        let z = shape.points.iter().find(|p| p.at.dist(q) <= TOL).map_or(0.0, |p| p.z);
        self.at_offset(face, q, z)
    }

    /// Some split lines contain other control points. Draw each constrained segment through those points.
    fn segments(&self, face: Face, shape: &Shape, a: P2, b: P2) -> Vec<[Pos2; 2]> {
        let mut inner: Vec<_> = shape
            .points
            .iter()
            .filter(|p| p.at.dist(a) > TOL && p.at.dist(b) > TOL && geom::dist_to_segment(p.at, a, b) <= TOL)
            .map(|p| (geom::param_on_segment(p.at, a, b), self.at_offset(face, p.at, p.z)))
            .collect();
        inner.sort_by(|p, q| p.0.total_cmp(&q.0));
        let points: Vec<_> = std::iter::once(self.at_vertex(face, shape, a))
            .chain(inner.into_iter().map(|(_, p)| p))
            .chain(std::iter::once(self.at_vertex(face, shape, b)))
            .collect();
        points.windows(2).map(|p| [p[0], p[1]]).filter(|[a, b]| a.is_finite() && b.is_finite()).collect()
    }

    /// A split line under the pointer. The face came from the view's nearest visible surface at that pixel.
    pub(crate) fn pick_edge(&self, face: Face, at: Pos2) -> Option<Sub> {
        if !self.can_edit(face) {
            return None;
        }
        let shape = shape(self.wall, face)?;
        shape
            .lines
            .iter()
            .flat_map(|l| self.segments(face, shape, l.a, l.b).into_iter().map(move |[a, b]| (Sub::Edge(l.a, l.b), (a, b))))
            .filter_map(|(sub, (a, b))| {
                let d = crate::sketch3d::to_segment(at, a, b);
                (d <= REACH).then_some((sub, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(sub, _)| sub)
    }

    /// Snap to a control point or a corner within reach before taking the surface intersection.
    pub(crate) fn land(&self, face: Face, at: Pos2, hit: P3) -> Option<(P2, bool)> {
        if !self.can_edit(face) {
            return None;
        }
        let q = face_uv(self.model, self.wall, hit);
        let outline = face_outline(self.model, self.wall);
        let [_, _, P2(length, height), _] = outline;
        if q.0 < -TOL || q.0 > length + TOL || q.1 < -TOL || q.1 > height + TOL {
            return None;
        }
        if !self.wall.shape.has_points() {
            // A plain wall's paint picker names faces by normal. Check the actual side plane to
            // exclude bevelled ends and opening reveals whose normals happen to face across the wall.
            let [x, y, _] = face_point_with_offset(self.model, self.wall, face, q, 0.0);
            if P2(hit[0], hit[1]).dist(P2(x, y)) > TOL {
                return None;
            }
        }
        let shape = shape(self.wall, face);
        let points = shape.into_iter().flat_map(|s| s.points.iter().map(|p| (p.at, self.at_offset(face, p.at, p.z))));
        let corners = outline.map(|q| {
            let at = shape.map_or_else(|| self.at_offset(face, q, 0.0), |shape| self.at_vertex(face, shape, q));
            (q, at)
        });
        if let Some(q) = nearest(points.chain(corners), at) {
            return Some((q, true));
        }
        Some((q, false))
    }

    /// Draw only marks on the face visible in this part of the picture, with the current pick highlighted.
    pub(crate) fn draw(
        &self,
        paint: &Painter,
        mode: Mode,
        lit: Option<(Face, Sub)>,
        landing: Option<(Face, (P2, bool))>,
        visible: impl Fn(Face, Pos2) -> bool,
        preview: Option<&Preview>,
    ) {
        let picked = preview.map(|p| (p.grip.face, Sub::Point(p.at))).or(match mode {
            Mode::Modify(Some(Pick { face, sub: Some(sub) })) => Some((face, sub)),
            _ => None,
        });
        for &face in &self.faces {
            let Some(original) = shape(self.wall, face) else { continue };
            let moving = preview.filter(|p| p.grip.face == face);
            let shape = moving.map_or(original, |p| &p.shape);
            let edit_colour = moving.filter(|p| p.error.is_some()).map_or(pal().accent, |_| pal().error);
            if let Some(edit) = moving
                && let Some(i) = original.points.iter().position(|p| p.at == edit.grip.at)
            {
                let old = &original.points[i];
                let point = &shape.points[i];
                let to = self.at_offset(face, point.at, point.z);
                if to.is_finite() {
                    let stroke = Stroke::new(1.0, edit_colour.gamma_multiply(0.5));
                    for guide in &edit.guides {
                        let points: Vec<_> = guide.iter().map(|world| (self.screen)(*world)).collect();
                        if points.iter().all(|at| at.is_finite()) {
                            paint.add(egui::Shape::line(points, stroke));
                        }
                    }
                    let from = self.at_offset(face, old.at, old.z);
                    if from.is_finite() && from.distance(to) > 5.0 {
                        paint.line_segment([from, to], stroke);
                        paint.circle_stroke(from, 3.0, stroke);
                    }
                }
            }
            for (l, old) in shape.lines.iter().zip(&original.lines) {
                let key = Some((face, Sub::Edge(l.a, l.b)));
                let affected = moving
                    .is_some_and(|p| geom::dist_to_segment(p.grip.at, old.a, old.b) <= TOL || geom::dist_to_segment(p.at, l.a, l.b) <= TOL);
                let stroke = if affected {
                    Stroke::new(2.5, edit_colour)
                } else if key == picked {
                    Stroke::new(3.0, pal().accent)
                } else if key == lit {
                    Stroke::new(3.0, pal().hover)
                } else {
                    Stroke::new(1.5, pal().accent)
                };
                for [a, b] in self.segments(face, shape, l.a, l.b) {
                    if affected || visible(face, a.lerp(b, 0.5)) {
                        paint.line_segment([a, b], stroke);
                    }
                }
            }
            for (p, old) in shape.points.iter().zip(&original.points) {
                let at = self.at_offset(face, p.at, p.z);
                let affected = moving.is_some_and(|edit| old.at == edit.grip.at);
                if at.is_finite() && (affected || visible(face, at)) {
                    let key = Some((face, Sub::Point(p.at)));
                    let selected = key == picked && (moving.is_none() || affected);
                    let (size, colour) = if selected {
                        (5.5, edit_colour)
                    } else if key == lit {
                        (5.0, pal().hover)
                    } else {
                        (3.0, pal().accent)
                    };
                    paint.circle_filled(at, size, colour);
                    if selected {
                        paint.circle_stroke(at, size, Stroke::new(1.5, pal().surface));
                        if let Some((a, b)) = self.normal_handle_for(face, p) {
                            let direction = (b - a).normalized();
                            let side = vec2(-direction.y, direction.x) * 4.0;
                            paint.line_segment([a + direction * size, b], Stroke::new(1.5, colour));
                            paint.add(egui::Shape::convex_polygon(
                                vec![b + direction * 5.0, b + side, b - direction * 5.0, b - side],
                                colour,
                                Stroke::new(1.0, pal().surface),
                            ));
                            if moving.is_some_and(|edit| edit.grip.offset) {
                                crate::canvas::tag(paint, b + vec2(12.0, -12.0), egui::Align2::LEFT_BOTTOM, self.model.length(p.z));
                            }
                        }
                        if moving.is_some_and(|edit| edit.snapped && edit.error.is_none()) {
                            crate::shape::snap_marker(paint, at, ShapeSnap::Endpoint);
                        }
                    }
                }
            }
        }
        if let Some((face, (q, snapped))) = landing {
            let at = self.at(face, q);
            if !at.is_finite() {
                return;
            }
            if let Mode::Split(Some((same, start))) = mode
                && same == face
            {
                let start = self.at(face, start);
                if start.is_finite() {
                    paint.line_segment([start, at], Stroke::new(1.5, pal().accent));
                }
            }
            if snapped {
                crate::shape::snap_marker(paint, at, ShapeSnap::Endpoint);
            } else {
                paint.circle_stroke(at, 4.0, Stroke::new(1.5, pal().accent));
            }
        }
    }
}

fn nearest(points: impl Iterator<Item = (P2, Pos2)>, at: Pos2) -> Option<P2> {
    points.map(|(q, p)| (q, at.distance(p))).filter(|&(_, d)| d <= REACH).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(q, _)| q)
}

impl BimApp {
    pub(crate) fn wall_face_shape_target(&self) -> Option<Id> {
        let [id] = self.selection.as_slice() else { return None };
        let model = &self.session.model;
        let wall = model.wall(*id)?;
        FACES.into_iter().any(|face| points_error(model, wall, face).is_none()).then_some(*id)
    }

    pub(crate) fn wall_face_shape_tools(&mut self, ui: &mut Ui, id: Id) {
        let on = |mode: Mode, tool: &Tool| match tool {
            Tool::WallFaceShape(active, current) => *active == id && std::mem::discriminant(current) == std::mem::discriminant(&mode),
            _ => false,
        };
        let resets: Vec<Face> =
            self.session.model.wall(id).into_iter().flat_map(|w| FACES.into_iter().filter(|&face| shape(w, face).is_some())).collect();
        let points = |app: &mut Self, ui: &mut Ui| {
            for (mode, icon, label) in [
                (Mode::Modify(None), Icon::ModifySubElements, msg!("Modify Sub Elements")),
                (Mode::Point, Icon::AddPoint, msg!("Add Point")),
            ] {
                if small_button(ui, icon, label, on(mode, &app.tool), mode.prompt()).clicked() {
                    app.set_tool(Tool::WallFaceShape(id, mode));
                }
            }
        };
        let lines_and_reset = |app: &mut Self, ui: &mut Ui| {
            let mode = Mode::Split(None);
            if small_button(ui, Icon::AddSplitLine, msg!("Add Split Line"), on(mode, &app.tool), mode.prompt()).clicked() {
                app.set_tool(Tool::WallFaceShape(id, mode));
            }
            let tip = msg!("Reset Shape: remove the points and split lines from the wall face");
            let r = ui.add_enabled_ui(!resets.is_empty(), |ui| small_button(ui, Icon::ResetShape, msg!("Reset Shape"), false, tip)).inner;
            match resets.as_slice() {
                [face] if r.clicked() => app.reset_wall_face_shape(id, *face),
                [_, _] => {
                    ribbon::choices(ui, &r, false, |ui| {
                        for face in resets {
                            if ui.button(t(face_label(face))).clicked() {
                                app.reset_wall_face_shape(id, face);
                                ui.close();
                            }
                        }
                    });
                }
                _ => {}
            }
        };
        if ribbon::listing() {
            points(self, ui);
            lines_and_reset(self, ui);
            if self.tool == Tool::Modify
                && first_placed_cloud(&self.session.model).is_some()
                && small_button(ui, Icon::PointCloud, FIT_FACE, false, FIT_FACE).clicked()
            {
                self.open_wall_face_fit(id, None);
                ui.close();
            }
        } else {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| points(self, ui));
                ui.horizontal(|ui| lines_and_reset(self, ui));
            });
        }
    }

    pub(crate) fn wall_face_shape_options(&mut self, ui: &mut Ui, id: Id, mode: Mode) {
        let hint = self.session.model.units.name();
        match mode {
            Mode::Point => {
                let l = ui.label(t("Offset from Surface:"));
                ui.add(TextEdit::singleline(&mut self.wall_face_offset).desired_width(64.0).hint_text(hint)).labelled_by(l.id);
            }
            Mode::Modify(mut pick) => {
                if let Some(Pick { face, sub: Some(Sub::Point(q)) }) = pick {
                    let l = ui.label(t("Offset:"));
                    let field = ui
                        .add(TextEdit::singleline(&mut self.wall_face_picked_offset).desired_width(64.0).hint_text(hint))
                        .labelled_by(l.id);
                    if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        self.set_wall_face_offset(id, face, q);
                    }
                    ui.separator();
                }
                for face in FACES {
                    let eligible = self.session.model.wall(id).is_some_and(|w| points_error(&self.session.model, w, face).is_none());
                    if eligible {
                        let selected = pick.is_some_and(|p| p.face == face);
                        if ui.selectable_label(selected, t(face_label(face))).clicked() && !selected {
                            pick = Some(Pick { face, sub: None });
                            self.select_wall_face(id, pick);
                        }
                    }
                }
                let shaped = pick.and_then(|pick| self.session.model.wall(id)?.shape.face(pick.face).as_ref());
                let mut smooth = shaped.is_some_and(FaceShape::is_smooth);
                let can_smooth = shaped.and_then(FaceShape::points).is_some_and(|s| !s.is_empty());
                let toggle = ui.add_enabled(can_smooth, egui::Checkbox::new(&mut smooth, t(msg!("Smooth Surface"))));
                if can_smooth
                    && toggle.changed()
                    && let Some(Pick { face, .. }) = pick
                {
                    self.run("edit_wall_face_shape", json!({"id": id, "face": face, "smooth": smooth}));
                }
                if first_placed_cloud(&self.session.model).is_some() && ui.button(t(FIT_FACE)).clicked() {
                    self.open_wall_face_fit(id, pick.map(|p| p.face));
                }
            }
            _ => {}
        }
    }

    fn open_wall_face_fit(&mut self, wall: Id, picked: Option<Face>) {
        let model = &self.session.model;
        if let Some(cloud) = first_placed_cloud(model) {
            self.wall_face_fit = Some(FitDialog {
                wall,
                face: picked.unwrap_or(Face::Exterior),
                cloud,
                spacing: model.field(DEFAULT_SPACING),
                reach: model.field(DEFAULT_REACH),
                report: None,
                error: None,
            });
        }
    }

    pub(crate) fn wall_face_fit_window(&mut self, ctx: &Context) {
        let Some(mut fit) = self.wall_face_fit.take() else { return };
        let model = &self.session.model;
        let Some(wall) = model.wall(fit.wall).filter(|_| self.wall_face_shape_target() == Some(fit.wall)) else { return };
        let faces: Vec<_> = FACES.into_iter().filter(|&face| points_error(model, wall, face).is_none()).collect();
        let lookup = model.lookup();
        let clouds: Vec<_> = lookup
            .rare("pointcloud")
            .filter_map(|id| match model.elements.get(id) {
                Some(Element::PointCloud(cloud)) => Some((id, cloud.cloud.as_str())),
                _ => None,
            })
            .collect();
        let [first_face, ..] = faces.as_slice() else { return };
        let [(first_cloud, _), ..] = clouds.as_slice() else { return };
        if !faces.contains(&fit.face) {
            fit.face = *first_face;
            fit.report = None;
            fit.error = None;
        }
        if !clouds.iter().any(|&(id, _)| id == fit.cloud) {
            fit.cloud = *first_cloud;
            fit.report = None;
            fit.error = None;
        }
        if fit.report.as_ref().is_some_and(|(source, _)| !Weak::ptr_eq(source, &Arc::downgrade(model))) {
            fit.report = None;
        }

        let (mut preview, mut apply, mut cancel) = (false, false, false);
        let r = Modal::new(egui::Id::unique("wall-face-fit"), t(FIT_FACE)).width(420.0).show(ctx, |ui| {
            popup::body(ui, |ui| {
                let before = (fit.face, fit.cloud);
                let mut edited = false;
                Grid::new("wall-face-fit-options").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    let label = ui.label(t("Face"));
                    ComboBox::from_id_salt("fit-face")
                        .selected_text(t(face_label(fit.face)))
                        .show_ui(ui, |ui| {
                            for &face in &faces {
                                ui.selectable_value(&mut fit.face, face, t(face_label(face)));
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    ui.end_row();
                    let label = ui.label(t("Point Cloud"));
                    let selected = clouds.iter().find(|&&(id, _)| id == fit.cloud).map_or("", |&(_, name)| name);
                    ComboBox::from_id_salt("fit-cloud")
                        .width(220.0)
                        .truncate()
                        .selected_text(format!("{selected} · {}", fit.cloud))
                        .show_ui(ui, |ui| {
                            for &(id, name) in &clouds {
                                ui.selectable_value(&mut fit.cloud, id, format!("{name} · {id}"));
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    ui.end_row();
                    for (label, text) in [("Spacing", &mut fit.spacing), (msg!("Search Distance"), &mut fit.reach)] {
                        let label = ui.label(t(label));
                        ui.horizontal(|ui| {
                            edited |= ui.add(TextEdit::singleline(text).desired_width(140.0)).labelled_by(label.id).changed();
                            ui.label(model.units.name());
                        });
                        ui.end_row();
                    }
                });
                if edited || (fit.face, fit.cloud) != before {
                    fit.report = None;
                    fit.error = None;
                }
                if let Some((_, report)) = &fit.report {
                    report.show(ui, model);
                }
                if let Some(error) = &fit.error {
                    ui.label(RichText::new(error).color(pal().error));
                }
            });
            popup::footer(ui, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    cancel = ui.button(t("Cancel")).clicked();
                    apply = ui.add_enabled(fit.report.is_some(), Button::new(t("Apply"))).clicked();
                    preview = ui.button(t("Preview")).clicked();
                });
            });
        });
        if cancel || r.should_close() {
            return;
        }
        if preview || apply {
            ctx.request_repaint();
            let result = self.run_wall_face_fit(&fit, preview).and_then(|result| {
                if preview { serde_json::from_value(result).map(Some).map_err(|error| error.to_string()) } else { Ok(None) }
            });
            match result {
                Ok(Some(report)) => {
                    fit.report = Some((Arc::downgrade(&self.session.model), report));
                    fit.error = None;
                }
                Ok(None) => {
                    self.set_tool(Tool::WallFaceShape(fit.wall, Mode::Modify(Some(Pick { face: fit.face, sub: None }))));
                    return;
                }
                Err(error) => {
                    fit.report = None;
                    fit.error = Some(error);
                }
            }
        }
        self.wall_face_fit = Some(fit);
    }

    fn run_wall_face_fit(&mut self, fit: &FitDialog, preview: bool) -> Result<Value, String> {
        let units = self.session.model.units;
        let parse = |text: &str| units.parse(text).ok_or_else(|| tf("`{}` is not a number", &[text.trim()]));
        let params = json!({
            "id": fit.wall,
            "face": fit.face,
            "cloud": fit.cloud,
            "spacing": parse(&fit.spacing)?,
            "reach": parse(&fit.reach)?,
            "preview": preview
        });
        self.exec("fit_wall_face_to_cloud", &params)
    }

    fn reset_wall_face_shape(&mut self, id: Id, face: Face) {
        if self.run("reset_wall_shape", json!({"id": id, "face": face})).is_some() {
            self.set_tool(Tool::Modify);
        }
    }

    fn wall_face_offset_value(&mut self, typed: &str) -> Option<f64> {
        let units = self.session.model.units;
        let value = units.parse(typed);
        if value.is_none() {
            self.status = Status { text: tf("Offset: a number in {}", &[units.name()]), error: true, folders: Vec::new() };
        }
        value
    }

    /// An edit preserves the identities of the points and split lines that remain.
    fn edit_wall_face_shape(&mut self, id: Id, face: Face, shape: &Shape) -> Option<Value> {
        self.run("edit_wall_face_shape", json!({"id": id, "face": face, "points": shape.points, "lines": shape.lines}))
    }

    pub(crate) fn wall_face_shape_commit(&mut self, id: Id, preview: Preview) {
        if !matches!(self.tool, Tool::WallFaceShape(active, Mode::Modify(_)) if active == id) || self.wall_face_shape_target() != Some(id) {
            return;
        }
        if let Some(error) = preview.error {
            self.status = Status { text: error, error: true, folders: Vec::new() };
            return;
        }
        let face = preview.grip.face;
        let Some(old) = self.session.model.wall(id).and_then(|w| shape(w, face)) else { return };
        if old == &preview.shape || self.edit_wall_face_shape(id, face, &preview.shape).is_some() {
            self.wall_face_shape_click(None, Some(Pick { face, sub: Some(Sub::Point(preview.at)) }));
        }
    }

    fn set_wall_face_offset(&mut self, id: Id, face: Face, q: P2) {
        let typed = self.wall_face_picked_offset.clone();
        let Some(z) = self.wall_face_offset_value(&typed) else { return };
        if self.wall_face_shape_target() != Some(id) {
            return;
        }
        let Some(mut shape) = self.session.model.wall(id).and_then(|w| shape(w, face)).cloned() else { return };
        let Some(point) = shape.points.iter_mut().find(|p| p.at == q) else { return };
        if point.z != z {
            point.z = z;
            self.edit_wall_face_shape(id, face, &shape);
        }
    }

    fn select_wall_face(&mut self, id: Id, picked: Option<Pick>) {
        self.tool = Tool::WallFaceShape(id, Mode::Modify(picked));
        let model = &self.session.model;
        self.wall_face_picked_offset = picked
            .and_then(|pick| match pick.sub {
                Some(Sub::Point(q)) => shape(model.wall(id)?, pick.face)?.points.iter().find(|p| p.at == q).map(|p| model.length(p.z)),
                _ => None,
            })
            .unwrap_or_default();
    }

    pub(crate) fn wall_face_shape_restore_pick(&mut self, before: &Model) {
        let Tool::WallFaceShape(id, Mode::Modify(Some(Pick { face, sub: Some(picked) }))) = self.tool else { return };
        let reconciled = before.wall(id).and_then(|wall| shape(wall, face)).and_then(|old| {
            let current = shape(self.session.model.wall(id)?, face)?;
            match picked {
                Sub::Point(q) => {
                    let part = old.points.iter().find(|p| p.at == q && p.id != 0)?.id;
                    current.points.iter().find(|p| p.id == part).map(|p| Sub::Point(p.at))
                }
                Sub::Edge(a, b) => {
                    let part = old.lines.iter().find(|l| l.a == a && l.b == b && l.id != 0)?.id;
                    current.lines.iter().find(|l| l.id == part).map(|l| Sub::Edge(l.a, l.b))
                }
            }
        });
        self.select_wall_face(id, Some(Pick { face, sub: reconciled }));
    }

    pub(crate) fn wall_face_shape_delete(&mut self) -> bool {
        let Tool::WallFaceShape(id, mode) = self.tool else { return false };
        if self.wall_face_shape_target() != Some(id) {
            return true;
        }
        let Mode::Modify(Some(Pick { face, sub: Some(picked) })) = mode else { return true };
        let face_only = Some(Pick { face, sub: None });
        let Some(mut shape) = self.session.model.wall(id).and_then(|w| shape(w, face)).cloned() else {
            self.select_wall_face(id, face_only);
            return true;
        };
        match picked {
            Sub::Point(q) => {
                if !shape.points.iter().any(|p| p.at == q) {
                    self.select_wall_face(id, face_only);
                    return true;
                }
                shape.points.retain(|p| p.at != q);
                shape.lines.retain(|l| l.a.dist(q) > TOL && l.b.dist(q) > TOL);
            }
            Sub::Edge(a, b) => {
                let count = shape.lines.len();
                shape.lines.retain(|l| l.a != a || l.b != b);
                if shape.lines.len() == count {
                    self.select_wall_face(id, face_only);
                    return true;
                }
            }
        }
        if self.edit_wall_face_shape(id, face, &shape).is_some() {
            self.select_wall_face(id, face_only);
        }
        true
    }

    pub(crate) fn wall_face_shape_click(&mut self, landed: Option<(Face, P2)>, picked: Option<Pick>) {
        let Tool::WallFaceShape(id, mode) = self.tool else { return };
        if self.wall_face_shape_target() != Some(id) {
            self.set_tool(Tool::Modify);
            return;
        }
        if let Mode::Modify(_) = mode {
            self.select_wall_face(id, picked);
            self.status = Status::default();
            return;
        }
        let Some((face, q)) = landed else {
            self.status = Status { text: t("Click on the selected wall face.").into(), error: true, folders: Vec::new() };
            return;
        };
        match mode {
            Mode::Point => {
                let typed = self.wall_face_offset.clone();
                let offset = if typed.trim().is_empty() { Some(0.0) } else { self.wall_face_offset_value(&typed) };
                let (Some(offset), model) = (offset, &self.session.model) else { return };
                let Some(wall) = model.wall(id) else { return };
                let z = face_offset_at(model, wall, face, q) + offset;
                self.run("add_wall_face_point", json!({"id": id, "face": face, "at": q, "z": z}));
            }
            Mode::Split(None) => {
                self.tool = Tool::WallFaceShape(id, Mode::Split(Some((face, q))));
                self.status = Status::default();
            }
            Mode::Split(Some((first, a))) => {
                if face != first {
                    self.status = Status { text: t(mode.prompt()).into(), error: true, folders: Vec::new() };
                    return;
                }
                if self.run("add_wall_face_split_line", json!({"id": id, "face": face, "a": a, "b": q})).is_some() {
                    self.tool = Tool::WallFaceShape(id, Mode::Split(None));
                }
            }
            Mode::Modify(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_on_offset_uses_the_point_depth_in_perspective() {
        let cam = Camera {
            azimuth: 90.0,
            elevation: 0.0,
            scale: 1.0,
            target: [0.0; 3],
            width: 800,
            height: 600,
            lens: Some(50.0),
            oblique: None,
        };
        let anchor = (360.0, 320.0);
        // At this nearness the point is half as far from the eye as the camera target.
        let point = cam.point_at(anchor, cam.eye_distance().unwrap());
        let outward = head_on_offset(&cam, point, anchor, (360.0, 300.0));
        let inward = head_on_offset(&cam, point, anchor, (360.0, 340.0));
        assert!((outward - 10.0).abs() < 1e-8, "{outward}");
        assert!((inward + 10.0).abs() < 1e-8, "{inward}");
    }
}
