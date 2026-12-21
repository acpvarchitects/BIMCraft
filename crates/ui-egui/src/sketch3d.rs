//! Sketch mode in the 3D view, as Revit's Edit Boundary there: a floor, ceiling, roof or shaft selected in 3D is sketched
//! where it is, its lines drawn over the picture on the element's own plane (`Model::sketch_plane`); a new one is sketched on the
//! view's work plane (`workplane.rs`). Modify picks a line
//! where it shows and drags a picked line's end over the plane; the Draw panel's shapes, Pick Walls and the sketch's Modify
//! tools click points on it, snapped as in its level's plan. Any other drag still turns the view. The sketch belongs to the
//! 3D view as one begun in a plan belongs to the plan (`BimApp::sketch_plan`).

use std::sync::Arc;

use bimcraft_i18n::msg;

use bimcraft_core::divide::Frame as DivideFrame;
use bimcraft_core::face::Chart;
use bimcraft_core::geom::P2;
use bimcraft_core::model::{Element, Id, Model};
use bimcraft_core::render::View;
use bimcraft_core::snap::{self, Reach};
use bimcraft_core::unrolled::{Facing, stored_uv_near};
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

    /// Section or elevation `view`'s drawing plane, for a filled region sketched in it: along its line from its start (a
    /// detail's, its parent's), and up from zero, the terms the view's annotation is in.
    pub(crate) fn of_view(m: &Model, view: Id) -> Option<Surface> {
        if m.plan_level(view).is_some() {
            return None;
        }
        let plane = bimcraft_core::drawing_plane::DrawingPlane::of(m, view)?;
        let u = plane.right;
        Some(Surface::Profile(Frame { origin: [plane.origin[0], plane.origin[1], 0.0], normal: [u[1], -u[0], 0.0] }))
    }

    /// The sketch's point `q` in the model.
    pub(crate) fn world(&self, q: P2) -> [f64; 3] {
        match self {
            Surface::Plan(p) => [q.0, q.1, p.at(q)],
            Surface::Profile(frame) => frame.point(q),
            Surface::Face(frame) => frame.point(q, 0.0).unwrap_or([q.0, q.1, 0.0]),
            Surface::Survey(chart) | Surface::Unrolled { chart, .. } => chart.point(q),
        }
    }

    fn chart(&self) -> Option<&Chart> {
        match self {
            Self::Survey(chart) | Self::Unrolled { chart, .. } => Some(chart),
            _ => None,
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
    Survey(Arc<Chart>),
    Unrolled { chart: Arc<Chart>, view: View, segments: Arc<[(P2, P2)]> },
    Plan(walls::Plane),
    Profile(Frame),
    Face(DivideFrame),
}

impl Plane {
    /// Share the drawing's exact viewport and invert its face-on projection when picking.
    pub(crate) fn unrolled(chart: Chart, rect: Rect, ppp: f32, view: View) -> Self {
        Self {
            // The flat projection shares the pixel scale used for snap and pick distances.
            cam: Camera {
                azimuth: 0.0,
                elevation: 0.0,
                scale: view.scale * f64::from(ppp),
                target: [0.0; 3],
                width: 1,
                height: 1,
                lens: None,
                oblique: None,
            },
            rect,
            ppp,
            surface: Surface::Unrolled { chart: chart.developed().into(), view, segments: Arc::from([]) },
        }
    }

    /// Where point `q` of the plane shows on screen.
    pub fn screen(&self, q: P2) -> Pos2 {
        if let Surface::Unrolled { chart, view, .. } = &self.surface {
            let (x, y) = view.px(Facing::of(chart).map(q));
            return self.rect.min + vec2(x, y);
        }
        self.project(self.surface.world(q))
    }

    fn path(&self, points: Vec<P2>) -> Vec<Pos2> {
        if matches!(self.surface, Surface::Unrolled { .. }) {
            return points.into_iter().map(|q| self.screen(q)).collect();
        }
        self.path_with(points, &self.cam.projection())
    }

    fn path_with(&self, points: Vec<P2>, project: &impl Fn([f64; 3]) -> (f64, f64, f64)) -> Vec<Pos2> {
        if matches!(self.surface, Surface::Unrolled { .. }) {
            return points.into_iter().map(|q| self.screen(q)).collect();
        }
        let screen = |world| {
            let (x, y, _) = project(world);
            self.screen_pixel(x, y)
        };
        if let Surface::Survey(chart) = &self.surface {
            return chart.lift_path(&points, 100.0).into_iter().map(screen).collect();
        }
        points.into_iter().map(|q| screen(self.surface.world(q))).collect()
    }

    fn unrolled_period(&self) -> Option<f64> {
        match &self.surface {
            Surface::Unrolled { chart, .. } => chart.period(),
            _ => None,
        }
    }

    /// The visible parts of a draft path, split at the two edges of the round face's developed strip.
    fn paths(&self, points: Vec<P2>) -> impl Iterator<Item = Vec<Pos2>> {
        self.path_copies(points).into_iter().map(|(path, _)| path)
    }

    /// Each visible path and the station shift from that copy back to its stored turn.
    fn path_copies(&self, points: Vec<P2>) -> Vec<(Vec<Pos2>, f64)> {
        let Some(period) = self.unrolled_period() else { return vec![(self.path(points), 0.0)] };
        let mut paths: Vec<(Vec<Pos2>, f64)> = Vec::new();
        let mut end: Option<P2> = None;
        for w in points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let Some(turns) = visible_turns(w, period, 0.0, period) else {
                end = None;
                continue;
            };
            let (first, last) = (*turns.start(), *turns.end());
            for turn in turns {
                let turn = if a.0 <= b.0 { turn } else { last - (turn - first) };
                let shift = turn as f64 * period;
                let a = a - P2(shift, 0.0);
                let b = b - P2(shift, 0.0);
                let d = b - a;
                let (a, b) = if d.0 == 0.0 {
                    (a, b)
                } else {
                    let t = -a.0 / d.0;
                    let u = (period - a.0) / d.0;
                    let start = t.min(u).max(0.0);
                    let end = t.max(u).min(1.0);
                    if start >= end {
                        continue;
                    }
                    (a + d * start, a + d * end)
                };
                if end.is_some_and(|q| q.dist(a) <= 1e-8)
                    && let Some((path, old_shift)) = paths.last_mut()
                    && *old_shift == shift
                {
                    path.push(self.screen(b));
                } else {
                    paths.push((vec![self.screen(a), self.screen(b)], shift));
                }
                end = Some(b);
            }
        }
        paths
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
        if matches!(self.surface, Surface::Unrolled { .. }) {
            return (self.screen(q), true);
        }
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

    /// Screen copies and the station shift that takes each copy back to the stored grip.
    fn grips(&self, q: P2) -> [Option<(Pos2, f64)>; 2] {
        let Some(period) = self.unrolled_period() else {
            let (at, visible) = self.grip(q);
            return [visible.then_some((at, 0.0)), None];
        };
        let u = q.0.rem_euclid(period);
        let primary = Some((self.screen(P2(u, q.1)), q.0 - u));
        let other = (u == 0.0).then(|| (self.screen(P2(period, q.1)), q.0 - period));
        [primary, other]
    }

    /// The plane's point under `at` on screen; none where the view is edge-on to it.
    pub fn at(&self, at: Pos2) -> Option<P2> {
        let px = (f64::from((at.x - self.rect.min.x) * self.ppp), f64::from((at.y - self.rect.min.y) * self.ppp));
        match self.surface {
            Surface::Survey(ref chart) => crate::survey_face::at(chart, &self.cam, px),
            Surface::Unrolled { ref chart, view, .. } => Some(Facing::of(chart).map(view.mm((at - self.rect.min).into()))),
            Surface::Plan(p) => self.cam.on_slope(px, p).map(|p| P2(p[0], p[1])),
            Surface::Profile(frame) => self.cam.on(px, frame.origin, frame.normal).map(|p| frame.coordinates(p)),
            Surface::Face(frame) => self.cam.on(px, frame.origin, frame.normal).and_then(|p| frame.local(p)).map(|(q, _)| q),
        }
        .filter(|p| p.0.is_finite() && p.1.is_finite())
    }

    /// The mm `points` on screen span, as the view is scaled: a reach on the plane, foreshortening aside.
    pub fn mm(&self, points: f64) -> f64 {
        points * f64::from(self.ppp) / self.cam.scale.max(1e-12)
    }

    /// The line nearest `at` within `PICK` points, and the station shift of its visible copy.
    fn line_at(&self, sk: &Sketch, at: Pos2) -> Option<(usize, f64)> {
        sk.lines
            .iter()
            .enumerate()
            .flat_map(|(i, l)| {
                self.path_copies(l.points()).into_iter().map(move |(path, shift)| {
                    let distance = path.windows(2).map(|w| to_segment(at, w[0], w[1])).fold(f32::INFINITY, f32::min);
                    (i, shift, distance)
                })
            })
            .filter(|(_, _, distance)| *distance <= PICK)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(i, shift, _)| (i, shift))
    }

    /// The end of a picked line of `sk` that shows within `GRIP` points of `at`: a grip.
    fn grip_at(&self, sk: &Sketch, at: Pos2) -> Option<Drag> {
        let periodic = self.unrolled_period().is_some();
        sk.picked
            .iter()
            .filter_map(|&i| sk.lines.get(i))
            .flat_map(|l| l.curve.handles())
            .flat_map(|from| {
                let copies = if periodic { self.grips(from) } else { [Some((self.screen(from), 0.0)), None] };
                copies.into_iter().flatten().map(move |(q, shift)| (from, shift, q.distance(at)))
            })
            .filter(|(from, _, d)| *d <= GRIP && (periodic || self.grip(*from).1))
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(from, shift, _)| if shift == 0.0 { Drag::Grip(from) } else { Drag::WrappedGrip { from, shift } })
    }
}

/// Copies of a path that can meet a horizontal interval, bounded as in face-linework clipping.
fn visible_turns(points: &[P2], period: f64, left: f64, right: f64) -> Option<std::ops::RangeInclusive<i64>> {
    let (lo, hi) = points.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)));
    let first = ((lo - right) / period).ceil();
    let last = ((hi - left) / period).floor();
    (first.is_finite() && last.is_finite() && last >= first && last - first < 64.0).then_some(first as i64..=last as i64)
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

    pub(crate) fn unrolled_sketch_plane(&self, rect: Rect, ppp: f32, view: View, segments: Arc<[(P2, P2)]>) -> Option<Plane> {
        let sk = self.sketch.as_ref().filter(|sk| sk.plan == Sheet::Unrolled)?;
        let (host, face, _) = sk.of.face_target()?;
        if self.unrolled_face()? != (host, face) {
            return None;
        }
        let chart = self.session.model.face_chart(host, face)?;
        let mut plane = Plane::unrolled(chart, rect, ppp, view);
        if let Surface::Unrolled { segments: on_face, .. } = &mut plane.surface {
            *on_face = segments;
        }
        Some(plane)
    }

    /// The surface a sketch begun in `sheet` lies on: Edit Profile's, a wall's face, in a section or an elevation too.
    pub(crate) fn sketch_face_in(&self, sheet: Sheet) -> Option<Surface> {
        let sk = self.sketch.as_ref().filter(|sk| sk.plan == sheet)?;
        match sk.of {
            Of::Survey { host, face, .. } => self.session.model.face_chart(host, face).map(|chart| {
                let chart = if sheet == Sheet::Unrolled { chart.developed() } else { chart };
                Surface::Survey(chart.into())
            }),
            Of::FaceLinework { host, face, .. } => {
                self.session.model.face_chart(host, face).map(|chart| Surface::Survey(chart.developed().into()))
            }
            Of::Profile(id) => Surface::of_wall(&self.session.model, id),
            Of::Region { view, .. } if sheet == Sheet::Section(view) => Surface::of_view(&self.session.model, view),
            _ if sheet != Sheet::View3D => None,
            Of::Edit(id) => self.session.model.sketch_plane(id).map(Surface::Plan),
            Of::Divide => self.dividing.as_ref().and_then(|d| d.face).map(Surface::Face),
            Of::RailingPath(id) => crate::railingtype::path_plane(&self.session.model, id).map(Surface::Plan),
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
        let on_lines = |traces: &[(P2, P2)], segments: &[(P2, P2)]| {
            let curves: Vec<bimcraft_core::curves::Curve> = sk.lines.iter().map(|l| l.curve.clone()).collect();
            snap::among(traces, segments, &curves, raw, reach, from, square, &self.snaps_now()).at
        };
        if let Of::Profile(id) = sk.of {
            return on_lines(&crate::profile::traces(m, id), &[]);
        }
        if let Surface::Unrolled { chart, segments, .. } = &plane.surface {
            if let Some(period) = plane.unrolled_period() {
                let window = reach.point.max(reach.line);
                let curves: Vec<_> = sk
                    .lines
                    .iter()
                    .flat_map(|l| {
                        visible_turns(&l.points(), period, raw.0 - window, raw.0 + window)
                            .into_iter()
                            .flatten()
                            .map(move |turn| l.curve.map(|q| q - P2(turn as f64 * period, 0.0)))
                    })
                    .collect();
                let previous = match &self.tool {
                    Tool::SketchLine(chain) => chain.last().copied(),
                    _ => None,
                };
                // Snap on the displayed strip, including directions inferred from earlier picks.
                let shift = previous.map_or(P2(0.0, 0.0), |p| stored_uv_near(chart, raw, p) - raw);
                let shifted: Vec<_> = from.iter().map(|p| *p - shift).collect();
                let snapped = snap::among(&[], segments, &curves, raw, reach, &shifted, square, &self.snaps_now()).at;
                return previous.map_or(snapped, |p| stored_uv_near(chart, snapped, p));
            }
            return on_lines(&[], segments);
        }
        if let Surface::Survey(chart) = &plane.surface {
            let edges: Vec<_> = chart.outline.iter().chain(&chart.openings).flat_map(|r| bimcraft_core::geom::ring_edges(r)).collect();
            return on_lines(&edges, &[]);
        }
        if matches!(sk.of, Of::RoofProfile(_)) {
            return on_lines(&[], &[]);
        }
        // A region in a section or an elevation: on what the view draws of its own, its levels and grids, and the sketch's
        // own lines, in the view's terms.
        if let Of::Region { view, .. } = sk.of
            && m.plan_level(view).is_none()
        {
            let mut under = bimcraft_core::drawing_plane::snap_lines(m, view, None);
            under.extend(sk.lines.iter().flat_map(|l| l.curve.points().windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()));
            return snap::snap_with(m, view, raw, reach, from, square, &self.snaps_now(), &under).at;
        }
        let (level, editing) = match sk.of {
            Of::Edit(id) | Of::RailingPath(id) => (m.elements.get(id).and_then(|e| m.level_of(e)).and_then(|g| m.elements.id(g)), Some(id)),
            Of::Contour(draft) => (draft.target.level(), None),
            Of::Ramp(level) | Of::PropertyLine(level) => (Some(level), None),
            Of::RampEdit(id) => (m.elements.get(id).and_then(|e| m.level_of(e)).and_then(|g| m.elements.id(g)), Some(id)),
            Of::Survey { .. } | Of::FaceLinework { .. } | Of::Region { .. } | Of::Form { .. } | Of::Profile(_) | Of::RoofProfile(_) => {
                (None, None)
            }
            // On a face: the sketch's own line ends, and the points it is drawn from.
            Of::Divide => {
                let ends = sk.lines.iter().flat_map(|l| l.curve.handles()).chain(from.iter().copied());
                return ends.filter(|q| q.dist(raw) <= reach.point).min_by(|a, b| a.dist(raw).total_cmp(&b.dist(raw))).unwrap_or(raw);
            }
        };
        let Some(level) = level else { return on_lines(&[], &[]) };
        let sketch = snap::Sketch { view: level, lines: &sk.lines, editing };
        snap::in_sketch(m, sketch, raw, reach, from, square, &self.snaps_now()).at
    }

    /// A grip on a round column stays on its own turn, even when the first outline vertex is on the other side.
    fn snapped_grip(&self, m: &Model, plane: &Plane, raw: P2, from: P2, shift: f64) -> P2 {
        let anchor = match &plane.surface {
            Surface::Survey(chart) if chart.period().is_some() => std::slice::from_ref(&from),
            _ => &[],
        };
        let snapped = self.snap3(m, plane, raw, anchor, false);
        if let Surface::Unrolled { chart, .. } = &plane.surface
            && chart.period().is_some()
        {
            return stored_uv_near(chart, snapped, from);
        }
        snapped + P2(shift, 0.0)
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
            sk.drag = plane.grip_at(sk, origin);
        }
        sk.drag.is_some()
    }

    /// The sketch over the 3D view's picture, and what the hand does to it: a held grip let go moves the ends there; a click
    /// (`click`, with the element `under` it, for Pick Walls and Pick Lines) picks a line in Modify, or is the next point of
    /// the tool in hand.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sketch3d(
        &mut self,
        ui: &Ui,
        response: &Response,
        p: &egui::Painter,
        plane: Plane,
        click: Option<Pos2>,
        under: Option<Id>,
        tab: bool,
    ) {
        let m = std::sync::Arc::clone(&self.session.model);
        let (hover, latest, shift) =
            ui.input(|i| (i.pointer.hover_pos().filter(|_| response.hovered()), i.pointer.latest_pos(), i.modifiers.shift));
        // A held grip let go: every end there moves to where it went, snapped; a quick one was a click, and moves nothing.
        if response.drag_stopped()
            && let Some((from, shift)) = self.sketch.as_mut().and_then(|sk| sk.drag.take()).and_then(Drag::grip)
            && !self.canvas.quick()
            && plane.grip(from).1
            && let Some(raw) = latest.and_then(|at| plane.at(at))
        {
            let to = self.snapped_grip(&m, &plane, raw, from, shift);
            if let Some(sk) = &mut self.sketch {
                sk.move_end(from, to);
            }
        }
        if let Some(at) = click {
            self.sketch3d_click(&m, &plane, at, under, click_modifiers(ui));
        }
        // Tab's chain of sketch lines in {3D}, as in a plan; the view says whether Tab was pressed, the input hook having it.
        if let Some(sk) = self.sketch.as_mut() {
            let reach = plane.mm(f64::from(PICK));
            if matches!(self.tool, Tool::Modify) {
                let at = hover.and_then(|at| {
                    let raw = plane.at(at)?;
                    if plane.unrolled_period().is_some() {
                        return plane.line_at(sk, at).map(|(_, shift)| raw + P2(shift, 0.0));
                    }
                    Some(raw)
                });
                if tab {
                    sk.chain_tab(at, reach, shift);
                } else {
                    sk.chain_track(at, reach);
                }
            } else {
                sk.chain_clear();
            }
        }
        let Some(sk) = &self.sketch else { return };
        let picking = matches!(self.tool, Tool::Modify | Tool::Trim(_) | Tool::TrimTo { .. }) && sk.drag.is_none();
        let over = hover.filter(|_| picking).and_then(|at| {
            let (i, _) = plane.line_at(sk, at)?;
            let label = if plane.unrolled_period().is_some() { at } else { plane.grip(sk.lines.get(i)?.middle()).0 };
            Some((i, label))
        });
        // The snapped cursor is for a grip being dragged and for what a sketch tool shows.
        let wanted = match sk.drag {
            Some(Drag::Grip(from) | Drag::WrappedGrip { from, .. }) => plane.grip(from).1,
            Some(Drag::Box(_)) => true,
            None => {
                matches!(self.tool, Tool::SketchLine(_) | Tool::SketchPick) || !self.passive && matches!(self.tool, Tool::PlaceFaceDxf(_))
            }
        };
        let cursor = hover.filter(|_| wanted).and_then(|at| plane.at(at)).map(|raw| match sk.drag.and_then(Drag::grip) {
            Some((from, shift)) => self.snapped_grip(&m, &plane, raw, from, shift),
            None => self.snap3(&m, &plane, raw, &self.sketch_from(), shift),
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
        sk.paint_on(
            p,
            |q| plane.grips(q).map(|p| p.map(|(at, _)| at)),
            |path| plane.paths(path),
            over,
            cursor,
            (&self.sketch_lit(), &sk.chain_members()),
        );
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
        if let (Tool::SketchLine(chain), Some(c), Some(hover)) = (&self.tool, cursor, hover) {
            let stroke = Stroke::new(2.0, pal().accent);
            for path in self.sketch3d_preview(c).into_iter().flat_map(|line| plane.paths(line)) {
                p.add(Shape::line(path, stroke));
            }
            let marker = if plane.unrolled_period().is_some() {
                plane
                    .grips(c)
                    .into_iter()
                    .flatten()
                    .map(|(at, _)| at)
                    .min_by(|a, b| a.distance(hover).total_cmp(&b.distance(hover)))
                    .unwrap_or_else(|| plane.screen(c))
            } else {
                plane.screen(c)
            };
            p.circle_stroke(marker, 4.0, Stroke::new(1.5, pal().accent));
            // How long the line to come is, as the plan says it.
            if let (Some(last), draw::Shape::Line | draw::Shape::Polyline) = (chain.last(), self.shape()) {
                let text = m.with_unit(last.dist(c));
                crate::canvas::tag(p, marker + vec2(12.0, -12.0), egui::Align2::LEFT_BOTTOM, text);
            }
        }
        if let (Tool::PlaceFaceDxf(placement), Some(chart), Some(anchor)) = (&self.tool, plane.surface.chart(), cursor)
            && let Ok((curves, _)) = placement.place(chart, anchor)
        {
            let stroke = Stroke::new(2.0, pal().accent);
            let shapes: Vec<_> = if plane.unrolled_period().is_some() {
                curves.into_iter().flat_map(|curve| plane.paths(curve.points())).map(|path| Shape::line(path, stroke)).collect()
            } else {
                let project = plane.cam.projection();
                curves.into_iter().map(|curve| Shape::line(plane.path_with(curve.points(), &project), stroke)).collect()
            };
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
                let shown = plane.path_copies(l.points());
                match crossing {
                    false => !shown.is_empty() && shown.iter().flat_map(|(path, _)| path).all(|q| r.contains(*q)),
                    true => {
                        shown.iter().flat_map(|(path, _)| path).any(|q| r.contains(*q))
                            || shown.iter().flat_map(|(path, _)| path.windows(2)).any(|w| crosses(r, w[0], w[1]))
                    }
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
            self.status = Status {
                text: crate::lang::t("The view is edge-on to the sketch's plane: turn it to pick on it.").into(),
                error: true,
                folders: Vec::new(),
            };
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
                if sk.chain_click(hit.map(|(i, _)| i), mods) {
                    return;
                }
                sk.chain_clear();
                if !(mods.shift || mods.command || mods.ctrl) {
                    sk.picked.clear();
                }
                if let Some((i, _)) = hit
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
                let Some(chart) = plane.surface.chart() else { return };
                if self.passive {
                    return;
                }
                let anchor = self.snap3(m, plane, raw, &self.sketch_from(), mods.shift);
                let placed = placement.place(chart, anchor);
                let Some(sk) = &mut self.sketch else { return };
                match placed.and_then(|(curves, skipped)| sk.add_dxf(curves).map(|()| skipped)) {
                    Ok(skipped) => {
                        self.status = Status {
                            text: crate::cad::FaceDxfPlacement::notice(skipped).unwrap_or_default(),
                            error: false,
                            folders: Vec::new(),
                        };
                        self.tool = Tool::Modify;
                    }
                    Err(text) => self.status = Status { text, error: true, folders: Vec::new() },
                }
            }
            &Tool::Vertex { delete } => {
                if plane.unrolled_period().is_some() {
                    if let Some((i, shift)) = self.sketch.as_ref().and_then(|sk| plane.line_at(sk, at)) {
                        self.sketch_vertex(i, raw + P2(shift, 0.0), delete);
                    }
                } else {
                    self.vertex_click(None, raw, reach, delete);
                }
            }
            Tool::Split | Tool::Trim(_) | Tool::TrimTo { .. } | Tool::Offset => {
                let p = self.snap3(m, plane, raw, &[], false);
                if plane.unrolled_period().is_some() {
                    if let Some((i, shift)) = self.sketch.as_ref().and_then(|sk| plane.line_at(sk, at)) {
                        let shift = P2(shift, 0.0);
                        self.sketch_modify_line(i, p + shift, raw + shift, shift);
                    }
                } else {
                    self.sketch_modify(p, raw, reach);
                }
            }
            Tool::Align(_) => {
                self.status = Status { text: crate::lang::t(ALIGN).into(), error: true, folders: Vec::new() };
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
    fn unrolled_sketch_uses_developed_coordinates_at_any_pixel_density() {
        let mut session = Session::new();
        let made = session.execute("wall", &json!({"points": [[0, 0], [4000, 0]], "height": 3000, "arc": 30})).unwrap();
        let host = session.model.guid(made["ids"][0].as_u64().unwrap());
        let chart = session.model.face_chart(host, FaceId::Exterior).unwrap();
        assert_ne!(chart.station_scale(), 1.0);
        let center = P2(1200.0, 1500.0);
        let q = center + P2(200.0, 100.0);
        let rect = Rect::from_min_size(egui::pos2(40.0, 80.0), vec2(401.25, 303.25));
        let view = View { width: 401, height: 303, cx: -center.0, cy: center.1, scale: 0.25, angle: 0.0 };
        let middle = rect.min + vec2(200.5, 151.5);
        let expected = middle + vec2(-50.0, -25.0);
        for ppp in [1.0, 2.0] {
            let plane = Plane::unrolled(chart.clone(), rect, ppp, view);
            assert_eq!(plane.grip(q), (expected, true));
            assert_eq!(plane.at(expected), Some(q));
            assert_eq!(plane.path(vec![center, q]), vec![middle, expected]);
            assert_eq!(plane.surface.world(q), chart.clone().developed().point(q));
        }
    }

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

        let cam = Camera {
            azimuth: 0.0,
            elevation: 0.0,
            scale: 0.2,
            target: [0.0, 0.0, 1250.0],
            width: 800,
            height: 600,
            lens: None,
            oblique: None,
        };
        let rect = Rect::from_min_size(egui::pos2(40.0, 80.0), vec2(400.0, 300.0));
        let mut plane = Plane { cam, rect, ppp: 2.0, surface: Surface::Survey(chart.into()) };
        assert_eq!(plane.grip_at(sketch, plane.screen(east)), Some(Drag::Grip(east)));
        assert_eq!(plane.grip_at(sketch, plane.screen(west)), None);

        plane.cam.azimuth = 180.0;
        assert_eq!(plane.grip_at(sketch, plane.screen(east)), None);
        assert_eq!(plane.grip_at(sketch, plane.screen(west)), Some(Drag::Grip(west)));
    }
}
