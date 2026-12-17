//! The navigation triad in a corner of the 3D view (`bimcraft_core::triad`): the x, y and z axes turning with the camera, with
//! their negative ends marked. A click on an end turns the camera to look from that side (top, bottom, front, back, left, right),
//! and a second click on the same end to the opposite side. With Alt held, a click on an end sets the work plane square to that
//! axis (the `work_plane` command), and a click on the triad's empty space goes back to the level. Hovering an end names the
//! view a click turns to (with Alt, what Alt would do).
//!
//! It is drawn over the 3D view's picture, whichever painter made it, and picks from the camera alone, so it picks the same on the
//! processor and on the graphics card. Its widget lies over the view's, so a click or a drag on it never reaches the model behind
//! it, and the view under it is not hovered.
//!
//! The nav bar's button swaps it for the navigation cube (`Orbit::cube`), in the same place: its faces, edges and corners turn the
//! camera to look from there (`bimcraft_core::triad::cube_turned`), and hovering a face names the view. Alt does nothing on it.

use bimcraft_core::triad::{self, End, Placed};
use bimcraft_core::view3d::{Camera, P3};
use egui::{Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use serde_json::json;

use crate::canvas::{click_modifiers, tag};
use crate::lang::{t, tc, tf};
use crate::orbit::Orbit;
use crate::style::canvas_pal;
use crate::{BimApp, Status};

/// The side of the triad's square, in points.
const SIZE: f32 = 92.0;
/// How far an end's marker stands from the middle at its farthest, in points.
const RADIUS: f32 = 30.0;
/// The markers' radii, positive and negative, and how near one a click is taken for it.
const POSITIVE: f32 = 9.0;
const NEGATIVE: f32 = 6.0;
const REACH: f32 = 10.0;
/// How far the triad stands clear of the navigation bar, and of the view's edge.
const GAP: f32 = 8.0;
/// The cube's half edge, in points, and how near a corner or an edge of it a click is taken for it.
const HALF: f32 = 24.0;
const CORNER_REACH: f32 = 8.0;
const EDGE_REACH: f32 = 5.0;

/// What the triad was asked for in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ask {
    /// Turn the camera to look from this end's side.
    Turn(End),
    /// Set the work plane square to this end's axis.
    Plane(End),
    /// Set the work plane back to the level.
    Level,
    /// The cube: turn the camera to look from this direction (a face's normal, an edge's middle or a corner).
    Orient([f64; 3]),
}

/// Where the pointer was over the triad in the last frame it was shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Over {
    /// On the triad's square at all.
    pub inside: bool,
    /// On one of its ends.
    pub end: Option<End>,
    /// On the cube: the direction a click there turns to.
    pub cube: Option<[f64; 3]>,
    /// Alt was held.
    pub alt: bool,
}

/// The colour of an axis: red for x, green for y, blue for z.
pub(crate) fn axis_color(axis: usize) -> Color32 {
    [Color32::from_rgb(222, 74, 68), Color32::from_rgb(86, 178, 90), Color32::from_rgb(64, 132, 232)][axis.min(2)]
}

impl Orbit {
    /// Where the triad stands in the 3D view `view`: left of the navigation bar, whose corner is `nav`, level with its top. None
    /// where the view is too small to hold it.
    pub(crate) fn triad_rect(view: Rect, nav: Pos2) -> Option<Rect> {
        let rect = Rect::from_min_size(pos2(nav.x - GAP - SIZE, nav.y), vec2(SIZE, SIZE));
        view.shrink(4.0).contains_rect(rect).then_some(rect)
    }

    /// The triad's widget for the frame, over the view's own in `view` (its navigation bar's corner at `nav`): what the pointer is
    /// over, and what a click there asks for. The camera it works from is the one on screen, which the user sees.
    pub(crate) fn triad_input(&mut self, ui: &Ui, view: Rect, nav: Pos2) -> Option<Ask> {
        self.triad = Over::default();
        let cam = self.camera?;
        let rect = Self::triad_rect(view.with_min_y(view.top() - self.up), nav)?;
        // Over the view's widget, which senses clicks and drags: both are the triad's here and not the view's.
        let response = ui.interact(rect, ui.id().with("triad"), Sense::click_and_drag());
        if self.cube {
            let cube_at = |at: Pos2| {
                let d = (at - rect.center()) / HALF;
                triad::cube_pick(&cam, (f64::from(d.x), f64::from(d.y)), f64::from(CORNER_REACH / HALF), f64::from(EDGE_REACH / HALF))
            };
            if let Some(at) = response.hover_pos() {
                let cube = cube_at(at);
                self.triad = Over { inside: true, cube, ..Over::default() };
                if cube.is_some() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
            }
            if response.clicked()
                && let Some(at) = response.interact_pointer_pos()
            {
                return cube_at(at).map(Ask::Orient);
            }
            return None;
        }
        let placed = triad::layout(&cam);
        let end_at = |at: Pos2| {
            let d = (at - rect.center()) / RADIUS;
            triad::pick(&placed, (f64::from(d.x), f64::from(d.y)), f64::from(REACH / RADIUS))
        };
        if let Some(at) = response.hover_pos() {
            let end = end_at(at);
            self.triad = Over { inside: true, end, alt: ui.input(|i| i.modifiers.alt), cube: None };
            if end.is_some() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
        }
        if response.clicked()
            && let Some(at) = response.interact_pointer_pos()
        {
            return match (end_at(at), click_modifiers(ui).alt) {
                (Some(end), false) => Some(Ask::Turn(end)),
                (Some(end), true) => Some(Ask::Plane(end)),
                (None, true) => Some(Ask::Level),
                (None, false) => None,
            };
        }
        None
    }

    /// What hovering the triad says: the view a click on the end turns to, with Alt the work plane it sets, and on empty space with
    /// Alt that it goes back to the level.
    pub(crate) fn triad_label(&self) -> Option<String> {
        let (over, cam) = (self.triad, self.camera?);
        // On the cube, a face names the view a click turns to; an edge or a corner has no name.
        if let Some(direction) = over.cube {
            let normal = direction.iter().filter(|v| v.abs() > 0.5).count() == 1;
            return normal.then(|| {
                let end = triad::ENDS.into_iter().find(|e| e.direction() == direction)?;
                Some(tc("side", end.side().name()).to_string())
            })?;
        }
        match (over.end, over.alt) {
            (Some(end), false) => Some(tc("side", triad::side_after(&cam, end).name()).to_string()),
            (Some(end), true) => Some(tf("Work plane square to the {} axis", &[end.axis_name()])),
            (None, true) if over.inside => Some(t("Work plane back to the level").to_string()),
            _ => None,
        }
    }

    /// The triad drawn on `p` over the 3D view in `view` (its navigation bar's corner at `nav`), as the camera `cam` shows it, the
    /// farthest end first, and what hovering it names.
    pub(crate) fn triad_draw(&self, p: &Painter, view: Rect, nav: Pos2, cam: &Camera) {
        let Some(rect) = Self::triad_rect(view.with_min_y(view.top() - self.up), nav) else { return };
        let over = self.triad;
        let ink = canvas_pal();
        let middle = rect.center();
        if self.cube {
            self.cube_draw(p, rect, cam);
            return;
        }
        // A faint ground under it, firmer while the pointer is over it, so the axes read on any model behind.
        let ground = if over.inside { 0.82 } else { 0.5 };
        p.circle_filled(middle, RADIUS + POSITIVE + 3.0, ink.panel.gamma_multiply(ground));
        for Placed { end, x, y, depth } in triad::layout(cam) {
            let at = middle + vec2(x as f32, y as f32) * RADIUS;
            if !at.is_finite() {
                continue;
            }
            let color = axis_color(end.axis());
            // Turned away from the viewer, fainter.
            let color = if depth < -0.01 { color.gamma_multiply(0.6) } else { color };
            let lit = over.end == Some(end);
            if end.positive() {
                p.line_segment([middle, at], Stroke::new(2.0, color));
                p.circle_filled(at, POSITIVE, color);
                p.text(at, Align2::CENTER_CENTER, end.letter(), FontId::proportional(11.0), Color32::WHITE);
            } else {
                p.line_segment([middle, at], Stroke::new(1.0, color));
                p.circle_filled(at, NEGATIVE, ink.panel);
                p.circle_stroke(at, NEGATIVE, Stroke::new(1.5, color));
                p.line_segment([at - vec2(2.5, 0.0), at + vec2(2.5, 0.0)], Stroke::new(1.5, color));
            }
            if lit {
                let r = if end.positive() { POSITIVE } else { NEGATIVE };
                p.circle_stroke(at, r + 2.5, Stroke::new(1.5, ink.accent));
            }
        }
        if let Some(label) = self.triad_label() {
            tag(p, rect.right_bottom() + vec2(0.0, 4.0), Align2::RIGHT_TOP, label);
        }
    }

    /// The navigation cube drawn on `p` in `rect`, as the camera `cam` shows it: the faces turned toward the viewer with their names
    /// on them, the edges stroked once, and what the pointer is on lit (a face filled, an edge stroked, a corner ringed).
    fn cube_draw(&self, p: &Painter, rect: Rect, cam: &Camera) {
        let (over, ink, middle) = (self.triad, canvas_pal(), rect.center());
        let at = |c: [f64; 3]| {
            let (x, y) = triad::cube_project(cam, c);
            middle + vec2(x as f32, y as f32) * HALF
        };
        let faces = triad::cube_faces(cam);
        for face in &faces {
            let points: Vec<Pos2> = face.corners.iter().map(|&c| at(c)).collect();
            if points.iter().any(|q| !q.is_finite()) {
                continue;
            }
            let lit = over.cube == Some(face.normal);
            let fill = if lit {
                ink.accent.gamma_multiply(0.45)
            } else if face.normal[2] > 0.5 {
                ink.surface
            } else {
                ink.panel
            };
            p.add(egui::Shape::convex_polygon(points.clone(), fill, Stroke::NONE));
            // The name lies on the face as Vibri's cube shows it: its glyphs' corners are carried to where the face's plane puts
            // them, so it turns and shortens with the face.
            if face.depth > 0.2 {
                let name = tc("side", face.side.name()).to_uppercase();
                let n = face.normal;
                let right = if n[2].abs() > 0.5 { [1.0, 0.0, 0.0] } else { [-n[1], n[0], 0.0] };
                let down = if n[2] > 0.5 {
                    [0.0, -1.0, 0.0]
                } else if n[2] < -0.5 {
                    [0.0, 1.0, 0.0]
                } else {
                    [0.0, 0.0, -1.0]
                };
                // Drawn as strokes (the lettering of drawings, `font.rs`) and not as a bitmap: lines carried onto the face's plane
                // stay sharp where glyphs from an atlas, shrunk or skewed, smear.
                let height = 7.0;
                let (w, y0) = (bimcraft_core::font::width(&name, height), height / 2.0);
                let stroke = Stroke::new(1.1, ink.text);
                for line in bimcraft_core::font::strokes(&name, -w / 2.0, y0, height) {
                    let points: Vec<Pos2> = line
                        .iter()
                        .map(|&(x, y)| {
                            let (x, y) = (f64::from(x / HALF), f64::from(y / HALF));
                            at([n[0] + right[0] * x + down[0] * y, n[1] + right[1] * x + down[1] * y, n[2] + right[2] * x + down[2] * y])
                        })
                        .collect();
                    p.add(egui::Shape::line(points, stroke));
                }
            }
        }
        // Each edge once, so two faces' shared one is not doubled.
        let outline = Stroke::new(1.0, ink.muted);
        let mut done: Vec<([f64; 3], [f64; 3])> = Vec::new();
        for face in &faces {
            for i in 0..4 {
                let (a, b) = (face.corners[i], face.corners[(i + 1) % 4]);
                if done.contains(&(b, a)) || done.contains(&(a, b)) {
                    continue;
                }
                done.push((a, b));
                p.line_segment([at(a), at(b)], outline);
            }
        }
        if let Some(hot) = over.cube {
            let lit = Stroke::new(3.0, ink.accent);
            let ones = hot.iter().filter(|v| v.abs() > 0.5).count();
            if ones == 3 {
                p.circle(at(hot), 4.0, ink.accent.gamma_multiply(0.5), lit);
            } else if ones == 2 {
                for (a, b) in done {
                    let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
                    if middle.iter().zip(hot).all(|(m, h)| (m - h).abs() < 1e-9) {
                        p.line_segment([at(a), at(b)], lit);
                    }
                }
            }
        }
        if let Some(label) = self.triad_label() {
            tag(p, rect.right_bottom() + vec2(0.0, 4.0), Align2::RIGHT_TOP, label);
        }
    }

    /// Where `end` shows on screen in the 3D view as last drawn (its navigation bar's corner at `nav`).
    #[cfg(test)]
    pub(crate) fn triad_at(&self, end: End, nav: Pos2) -> Option<Pos2> {
        let (cam, rect) = (self.camera?, Self::triad_rect(self.rect.with_min_y(self.rect.top() - self.up), nav)?);
        let p = triad::layout(&cam).into_iter().find(|p| p.end == end)?;
        Some(rect.center() + vec2(p.x as f32, p.y as f32) * RADIUS)
    }

    /// Where `point` of the cube (every coordinate -1, 0 or 1) shows on screen in the view as last drawn (its navigation bar's corner
    /// at `nav`).
    #[cfg(test)]
    pub(crate) fn cube_at(&self, point: [f64; 3], nav: Pos2) -> Option<Pos2> {
        let (cam, rect) = (self.camera?, Self::triad_rect(self.rect.with_min_y(self.rect.top() - self.up), nav)?);
        let (x, y) = triad::cube_project(&cam, point);
        Some(rect.center() + vec2(x as f32, y as f32) * HALF)
    }

    /// A point on the triad's square that no end is near, for a click on its empty space.
    #[cfg(test)]
    pub(crate) fn triad_empty(&self, nav: Pos2) -> Option<Pos2> {
        let (cam, rect) = (self.camera?, Self::triad_rect(self.rect.with_min_y(self.rect.top() - self.up), nav)?);
        let placed = triad::layout(&cam);
        // The square's corners, which the circle of the axes leaves clear.
        let (far, d) = (f64::from(REACH * 2.0 / RADIUS), SIZE / 2.0 - 4.0);
        [vec2(-d, d), vec2(d, d), vec2(-d, -d), vec2(d, -d)].into_iter().map(|c| rect.center() + c).find(|at| {
            triad::pick(&placed, (f64::from((at.x - rect.center().x) / RADIUS), f64::from((at.y - rect.center().y) / RADIUS)), far)
                .is_none()
        })
    }
}

/// The project's 3D view's triad: the `Orbit`'s, placed beside the window's navigation bar, and what Alt and a click on it do to
/// the project's work plane.
impl BimApp {
    /// Where the triad stands in the project's 3D view `view`.
    #[cfg(test)]
    pub(crate) fn triad_rect(&self, view: Rect) -> Option<Rect> {
        Orbit::triad_rect(view, self.nav_corner(view))
    }

    /// What hovering the project's triad says.
    #[cfg(test)]
    pub(crate) fn triad_label(&self) -> Option<String> {
        self.orbit.triad_label()
    }

    /// Alt and a click on `end`: the work plane square to its axis, through the point of the plane the view was on nearest `target`.
    pub(crate) fn triad_plane(&mut self, end: End, target: P3) {
        let m = &self.session.model;
        let current = m.work_plane(m.default_3d()).resolve(m).ok();
        let surface = triad::plane(current.as_ref(), target, end);
        if self.run("work_plane", json!({"surface": surface})).is_some() {
            self.status = Status { text: tf("Work plane square to the {} axis", &[end.axis_name()]), error: false };
        }
    }

    /// Alt and a click on the triad's empty space: the work plane back to the level, the lowest as a 3D view with none of its own
    /// sketches on. Nothing to do (and no undo step) where it is there already.
    pub(crate) fn triad_level(&mut self) {
        let m = &self.session.model;
        let own = m
            .default_3d()
            .is_some_and(|v| matches!(m.elements.get(v), Some(bimcraft_core::model::Element::View3D(v3)) if v3.work_plane.is_some()));
        if !own {
            self.status = Status { text: t("The work plane is on the level already").into(), error: false };
        } else if self.run("work_plane", json!({})).is_some() {
            self.status = Status { text: t("Work plane back to the level").into(), error: false };
        }
    }

    /// Where `end` shows on screen in the project's 3D view as last drawn.
    #[cfg(test)]
    pub(crate) fn triad_at(&self, end: End) -> Option<Pos2> {
        self.orbit.triad_at(end, self.nav_corner(self.orbit.rect))
    }

    /// A point on the project's triad's square that no end is near, for a click on its empty space.
    #[cfg(test)]
    pub(crate) fn triad_empty(&self) -> Option<Pos2> {
        self.orbit.triad_empty(self.nav_corner(self.orbit.rect))
    }
}
