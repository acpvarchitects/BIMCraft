//! The wall's face editor: picks from the displayed 3D view, local coordinates in the model, and one command per edit.

use bimcraft_core::geom::{self, P2};
use bimcraft_core::model::{Id, Model, Shape, TOL, Wall};
use bimcraft_core::view3d::{P3, ShapeSnap};
use bimcraft_core::walls::shape::{
    Face, FaceShape, face_offset_at, face_outline, face_point, face_point_with_offset, face_uv, points_error,
};
use bimcraft_i18n::msg;
use egui::{Key, Painter, Pos2, Stroke, TextEdit, Ui};
use serde_json::{Value, json};

use crate::icons::Icon;
use crate::lang::{t, tf};
use crate::shape::Sub;
use crate::style::pal;
use crate::{BimApp, Status, Tool, ribbon, small_button};

const FACES: [Face; 2] = [Face::Exterior, Face::Interior];
const REACH: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Point,
    Split(Option<(Face, P2)>),
    Modify(Option<(Face, Sub)>),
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
    match wall.shape.face(face) {
        Some(FaceShape::Points(shape)) => Some(shape),
        _ => None,
    }
}

/// The point and split line marks of the selected wall, projected through the camera that drew it.
pub(crate) struct View<'a> {
    model: &'a Model,
    wall: &'a Wall,
    faces: Vec<Face>,
    screen: &'a dyn Fn(P3) -> Pos2,
}

impl<'a> View<'a> {
    pub(crate) fn new(model: &'a Model, id: Id, screen: &'a dyn Fn(P3) -> Pos2) -> Option<Self> {
        let wall = model.wall(id)?;
        let faces = FACES.into_iter().filter(|&face| points_error(model, wall, face).is_none()).collect();
        Some(Self { model, wall, faces, screen })
    }

    fn at(&self, face: Face, q: P2) -> Pos2 {
        (self.screen)(face_point(self.model, self.wall, face, q))
    }

    fn at_offset(&self, face: Face, q: P2, z: f64) -> Pos2 {
        (self.screen)(face_point_with_offset(self.model, self.wall, face, q, z))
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

    /// A mark under the pointer. The face came from the view's nearest visible surface at that pixel.
    pub(crate) fn pick(&self, face: Face, at: Pos2) -> Option<Sub> {
        if !self.faces.contains(&face) {
            return None;
        }
        let shape = shape(self.wall, face)?;
        if let Some(q) = nearest(shape.points.iter().map(|p| (p.at, self.at_offset(face, p.at, p.z))), at) {
            return Some(Sub::Point(q));
        }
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
        if !self.faces.contains(&face) {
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
    ) {
        let picked = match mode {
            Mode::Modify(picked) => picked,
            _ => None,
        };
        for &face in &self.faces {
            let Some(shape) = shape(self.wall, face) else { continue };
            for l in &shape.lines {
                let key = Some((face, Sub::Edge(l.a, l.b)));
                let stroke = if key == picked {
                    Stroke::new(3.0, pal().accent)
                } else if key == lit {
                    Stroke::new(3.0, pal().hover)
                } else {
                    Stroke::new(1.5, pal().accent)
                };
                for [a, b] in self.segments(face, shape, l.a, l.b) {
                    if visible(face, a.lerp(b, 0.5)) {
                        paint.line_segment([a, b], stroke);
                    }
                }
            }
            for p in &shape.points {
                let at = self.at_offset(face, p.at, p.z);
                if at.is_finite() && visible(face, at) {
                    let key = Some((face, Sub::Point(p.at)));
                    let (size, colour) = if key == picked {
                        (5.5, pal().accent)
                    } else if key == lit {
                        (5.0, pal().hover)
                    } else {
                        (3.0, pal().accent)
                    };
                    paint.circle_filled(at, size, colour);
                    if key == picked {
                        paint.circle_stroke(at, size, Stroke::new(1.5, pal().surface));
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
            Mode::Modify(Some((face, Sub::Point(q)))) => {
                let l = ui.label(t("Offset:"));
                let field =
                    ui.add(TextEdit::singleline(&mut self.wall_face_picked_offset).desired_width(64.0).hint_text(hint)).labelled_by(l.id);
                if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    self.set_wall_face_offset(id, face, q);
                }
            }
            _ => {}
        }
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
            self.status = Status { text: tf("Offset: a number in {}", &[units.name()]), error: true };
        }
        value
    }

    /// An edit preserves the identities of the points and split lines that remain.
    fn edit_wall_face_shape(&mut self, id: Id, face: Face, shape: &Shape) -> Option<Value> {
        self.run("edit_wall_face_shape", json!({"id": id, "face": face, "points": shape.points, "lines": shape.lines}))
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

    pub(crate) fn wall_face_shape_delete(&mut self) -> bool {
        let Tool::WallFaceShape(id, mode) = self.tool else { return false };
        if self.wall_face_shape_target() != Some(id) {
            return true;
        }
        let Mode::Modify(Some((face, picked))) = mode else { return true };
        let Some(mut shape) = self.session.model.wall(id).and_then(|w| shape(w, face)).cloned() else { return true };
        match picked {
            Sub::Point(q) => {
                shape.points.retain(|p| p.at != q);
                shape.lines.retain(|l| l.a.dist(q) > TOL && l.b.dist(q) > TOL);
            }
            Sub::Edge(a, b) => shape.lines.retain(|l| l.a != a || l.b != b),
        }
        if self.edit_wall_face_shape(id, face, &shape).is_some() {
            self.tool = Tool::WallFaceShape(id, Mode::Modify(None));
            self.wall_face_picked_offset.clear();
        }
        true
    }

    pub(crate) fn wall_face_shape_click(&mut self, landed: Option<(Face, P2)>, picked: Option<(Face, Sub)>) {
        let Tool::WallFaceShape(id, mode) = self.tool else { return };
        if self.wall_face_shape_target() != Some(id) {
            self.set_tool(Tool::Modify);
            return;
        }
        if let Mode::Modify(_) = mode {
            self.tool = Tool::WallFaceShape(id, Mode::Modify(picked));
            let model = &self.session.model;
            self.wall_face_picked_offset = picked
                .and_then(|(face, sub)| match sub {
                    Sub::Point(q) => shape(model.wall(id)?, face)?.points.iter().find(|p| p.at == q).map(|p| model.length(p.z)),
                    Sub::Edge(_, _) => None,
                })
                .unwrap_or_default();
            self.status = Status::default();
            return;
        }
        let Some((face, q)) = landed else {
            self.status = Status { text: t("Click on the selected wall face.").into(), error: true };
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
                    self.status = Status { text: t(mode.prompt()).into(), error: true };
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
