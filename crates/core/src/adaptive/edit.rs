//! Modelling an adaptive family as in Revit's family editor: reference points placed on a work plane or hosted on a line, made
//! adaptive in the order they are made so, lines drawn through points, forms made from profiles, points moved, elements
//! deleted with what depends on them, and what the pointer is over in a picture of the evaluation. Each edit changes the
//! canonical [`Definition`]; nothing here keeps state of its own.
use super::frame::norm;
use super::{
    Appearance, CurveLocation, Definition, Evaluated, Evaluation, Frame, Host, LoadedProfile, Measurement, Mesh, Node, Operation,
    OrientsTo, Placement, Plane, PointType, Transform, WorkPlane, plane_of,
};
use crate::family::{Expr, PlaneRef, Planes, REF_LEVEL, Val};
use crate::geom::{P2, SelectBox};
use crate::view3d::{P3, add, dot, mul, sub};
use std::collections::{BTreeMap, BTreeSet};

/// `placement` with each frame, binding and point host under the number `to` gives its number, those it gives none left out.
fn renumber(placement: &Placement, to: impl Fn(u32) -> Option<u32>) -> Placement {
    Placement {
        frames: placement.frames.iter().filter_map(|(k, f)| Some((to(*k)?, *f))).collect(),
        context: placement.context.clone(),
        bindings: placement.bindings.iter().filter_map(|(k, b)| Some((to(*k)?, b.clone()))).collect(),
        handles: placement.handles.clone(),
        hosts: placement.hosts.iter().filter_map(|(k, h)| Some((to(*k)?, *h))).collect(),
    }
}

/// What the pointer is over in a picture of an evaluation.
#[derive(Clone, Debug, PartialEq)]
pub enum Picked {
    Point(String),
    /// A curve, and the normalized parameter (as [`Measurement::NormalizedCurveParameter`] reads it) of the place on it nearest the pointer.
    Curve(String, f64),
    Form(String),
}

impl Picked {
    pub fn id(&self) -> &str {
        match self {
            Picked::Point(id) | Picked::Curve(id, _) | Picked::Form(id) => id,
        }
    }
}

/// How far, px, the pointer may be from a point or a line and still be over it.
pub const REACH: f64 = 8.0;

/// The nearest point on segment `a`–`b` to `p`, as the fraction of the way from `a`, and how far `p` is from it.
fn on_segment(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> (f64, f64) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let f = if length < 1e-12 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0) };
    let (x, y) = (a.0 + dx * f, a.1 + dy * f);
    (f, (p.0 - x).hypot(p.1 - y))
}

/// The front of a projected form triangle at the pointer, including its visible edge when seen edge-on.
fn form_depth_at(q: [(f64, f64, f64); 3], at: (f64, f64)) -> Option<f64> {
    // The renderer and pointer use f32 screen coordinates, while the projected mesh retains f64 precision.
    const EDGE_EPS_PX: f64 = 0.001;
    let [a, b, c] = q;
    let x = (a.0.min(b.0).min(c.0) - EDGE_EPS_PX)..=(a.0.max(b.0).max(c.0) + EDGE_EPS_PX);
    let y = (a.1.min(b.1).min(c.1) - EDGE_EPS_PX)..=(a.1.max(b.1).max(c.1) + EDGE_EPS_PX);
    if !x.contains(&at.0) || !y.contains(&at.1) {
        return None;
    }
    crate::geom::depth_at(q, at).or_else(|| {
        // Multiple edges of an edge-on face pass through the same pixel at different depths.
        [(a, b), (b, c), (c, a)]
            .into_iter()
            .filter_map(|(a, b)| {
                let (t, distance) = on_segment((a.0, a.1), (b.0, b.1), at);
                let z = a.2 + t * (b.2 - a.2);
                (distance <= EDGE_EPS_PX && z.is_finite()).then_some(z)
            })
            .max_by(f64::total_cmp)
    })
}

impl Evaluation {
    /// The first candidate at pixel `at`. See [`Self::pick_all`] for their order.
    pub fn pick(&self, screen: &dyn Fn(P3) -> Option<(f64, f64, f64)>, at: (f64, f64)) -> Option<Picked> {
        self.pick_all(screen, at).into_iter().next()
    }

    /// Everything under the pointer in Tab order. Points and curves within [`REACH`] come first, nearest first in each
    /// group. Each curve occurs once, at its nearest parameter. Forms follow from front to back. Equal hits keep evaluation
    /// order. `screen` returns the projected pixel and its depth (larger is nearer), or `None` behind the eye.
    pub fn pick_all(&self, screen: &dyn Fn(P3) -> Option<(f64, f64, f64)>, at: (f64, f64)) -> Vec<Picked> {
        let xy = |p: P3| screen(p).map(|(x, y, _)| (x, y));
        let mut points = Vec::new();
        let mut curves = Vec::new();
        let mut forms = Vec::new();
        for id in &self.order {
            match self.values.get(id) {
                Some(Evaluated::Point { frame }) => {
                    if let Some((x, y)) = xy(frame.origin) {
                        let distance = (x - at.0).hypot(y - at.1);
                        if distance <= REACH {
                            points.push((distance, Picked::Point(id.clone())));
                        }
                    }
                }
                Some(Evaluated::Curve { curve }) => {
                    let mut samples = curve.samples();
                    if curve.closed
                        && let Some(first) = samples.first().copied()
                    {
                        samples.push(first);
                    }
                    let marks = curve.marks();
                    let nearest = samples
                        .windows(2)
                        .enumerate()
                        .filter_map(|(i, segment)| {
                            let (fraction, distance) = on_segment(xy(segment[0])?, xy(segment[1])?, at);
                            (distance <= REACH).then_some((distance, super::Curve::drawn_at(&marks, i, fraction)))
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0));
                    if let Some((distance, parameter)) = nearest {
                        curves.push((distance, Picked::Curve(id.clone(), parameter)));
                    }
                }
                Some(Evaluated::Form { mesh, .. }) => {
                    let depth = mesh
                        .triangles()
                        .iter()
                        .filter_map(|t| form_depth_at([screen(t[0])?, screen(t[1])?, screen(t[2])?], at))
                        .max_by(f64::total_cmp);
                    if let Some(depth) = depth {
                        forms.push((depth, Picked::Form(id.clone())));
                    }
                }
                None => {}
            }
        }
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        curves.sort_by(|a, b| a.0.total_cmp(&b.0));
        forms.sort_by(|a, b| b.0.total_cmp(&a.0));
        points.into_iter().chain(curves).chain(forms).map(|(_, hit)| hit).collect()
    }

    /// The work plane under the pointer, for Placement Plane's Pick: of each point's three planes (squares `half` mm from it
    /// each way), the one nearest the eye where the pointer's ray meets it; with none under it, of the family's planes that
    /// Placement Plane lists (`planes`: the datums, its named planes, its reference lines' faces; as far as box `room`
    /// reaches), the nearest. A point's planes come first, as in Revit: the family's fill the room, so one in front of a
    /// point would hide them. `hit` gives where the ray meets the plane through a point square to a direction, `depth` how
    /// near the eye a point is (larger is nearer).
    pub fn pick_plane(
        &self,
        planes: Planes,
        hit: &dyn Fn(P3, P3) -> Option<P3>,
        depth: &dyn Fn(P3) -> f64,
        half: f64,
        room: (P3, P3),
    ) -> Option<WorkPlane> {
        let mut best: Option<(f64, WorkPlane)> = None;
        let consider = |best: &mut Option<(f64, WorkPlane)>, p: P3, plane: WorkPlane| {
            let z = depth(p);
            if z.is_finite() && best.as_ref().is_none_or(|(b, _)| z > *b + 1e-6) {
                *best = Some((z, plane));
            }
        };
        for id in &self.order {
            if let Some(Evaluated::Point { frame }) = self.values.get(id) {
                for plane in [Plane::Xy, Plane::Xz, Plane::Yz] {
                    let f = plane_of(*frame, plane);
                    if let Some(p) = hit(f.origin, f.z) {
                        let local = f.inverse_point(p);
                        if local[0].abs() <= half && local[1].abs() <= half {
                            consider(&mut best, p, WorkPlane::Point { point: id.clone(), plane });
                        }
                    }
                }
            }
        }
        if best.is_some() {
            return best.map(|(_, plane)| plane);
        }
        let (lo, hi) = room;
        for (r, _) in planes.listed() {
            let Ok(f) = planes.frame(&r) else { continue };
            if let Some(p) = hit(f.origin, f.z)
                && (0..3).all(|i| p[i] >= lo[i] - 1e-6 && p[i] <= hi[i] + 1e-6)
            {
                consider(&mut best, p, WorkPlane::Plane(r));
            }
        }
        best.map(|(_, plane)| plane)
    }

    /// What a selection box from pixel `a` to pixel `b` takes, as Revit's: dragged left to right (a window), what lies wholly
    /// inside it; right to left (a crossing), what it touches, by the rule every view's box goes by ([`SelectBox`]). In the
    /// order of the evaluation; `screen` as for [`Evaluation::pick`].
    pub fn in_box(&self, screen: &dyn Fn(P3) -> Option<(f64, f64, f64)>, a: (f64, f64), b: (f64, f64)) -> Vec<String> {
        let boxed = SelectBox::dragged(P2(a.0, a.1), P2(b.0, b.1));
        let mut out = Vec::new();
        for id in &self.order {
            // Each element as the pieces it is drawn with: a point, a line's run of samples, a form's triangles' edges.
            let segments: Vec<(P3, P3)> = match self.values.get(id) {
                Some(Evaluated::Point { frame }) => vec![(frame.origin, frame.origin)],
                Some(Evaluated::Curve { curve }) => {
                    let mut samples = curve.samples();
                    if curve.closed
                        && let Some(first) = samples.first().copied()
                    {
                        samples.push(first);
                    }
                    samples.windows(2).map(|w| (w[0], w[1])).collect()
                }
                Some(Evaluated::Form { mesh, .. }) => {
                    mesh.triangles().iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).collect()
                }
                None => continue,
            };
            let at = |p: P3| screen(p).map(|s| P2(s.0, s.1));
            let on_screen: Option<Vec<(P2, P2)>> = segments.iter().map(|(p, q)| Some((at(*p)?, at(*q)?))).collect();
            // Wholly behind the eye, or partly: not taken.
            if on_screen.is_some_and(|pieces| boxed.takes(&pieces)) {
                out.push(id.clone());
            }
        }
        out
    }

    /// Where point `id` is, evaluated.
    pub fn origin(&self, id: &str) -> Option<P3> {
        match self.values.get(id) {
            Some(Evaluated::Point { frame }) => Some(frame.origin),
            _ => None,
        }
    }

    /// Where the reference point [`Definition::add_point_on`] would draw on work plane `plane` at `at` stands, as this
    /// evaluation has the points and `planes` the family's planes: what Point Element shows at the pointer before its click.
    /// None where it would draw none.
    pub fn point_on(&self, plane: &WorkPlane, at: P3, planes: Planes) -> Option<P3> {
        if !at.iter().all(|v| v.is_finite() && v.abs() <= 1e9) {
            return None;
        }
        // As `add_point_on` draws it: square onto the plane, in its axes (on a point's plane, at an offset in it).
        let f = plane.frame(self, planes)?;
        let local = f.inverse_point(at);
        let p = f.point([local[0], local[1], 0.]);
        p.iter().all(|v| v.is_finite()).then_some(p)
    }

    /// Where the reference point [`Definition::add_hosted_point`] would host on curve `curve` at normalized parameter `t`
    /// stands, evaluated: what Point Element shows over a line before its click. None for no curve there, or a `t` that
    /// isn't finite.
    pub fn point_on_curve(&self, curve: &str, t: f64) -> Option<P3> {
        let Some(Evaluated::Curve { curve: c }) = self.values.get(curve) else { return None };
        // A Bezier has its four controls, any other line two or more: what the evaluation's own hosted points stand on.
        let controls = c.controls.len();
        if !t.is_finite() || if c.bezier { controls != 4 } else { controls < 2 } {
            return None;
        }
        // As the evaluation stands the point `add_hosted_point` makes: at the parameter, framed along the line.
        let location =
            CurveLocation { measurement: Measurement::NormalizedCurveParameter, value: Expr::Number(t.clamp(0., 1.)), from_end: false };
        let u = c.parameter(&location, &BTreeMap::new()).ok()?;
        let origin = c.point(u);
        let (normal, _, _) = c.normals(u).ok()?;
        Frame::from_tangent(origin, c.tangent(u).ok()?, normal).ok()?;
        origin.iter().all(|v| v.is_finite()).then_some(origin)
    }
}

/// Whose axes a point has while elements are rotated ([`Definition::rotate_elements`]).
enum AxesOf {
    /// Those of this point, one of the elements, on a work plane or adaptive: Rotate moves it and leaves its axes.
    Own(String),
    /// Those of a line or a form that is rotated, so they turn with it.
    Turning,
    /// Those of something that isn't rotated.
    Still,
}

impl Definition {
    /// An id no node has: `stem` and the first free number.
    pub fn fresh_id(&self, stem: &str) -> String {
        let taken: BTreeSet<&str> = self.nodes.iter().map(|n| n.id.as_str()).collect();
        (1..).map(|n| format!("{stem}{n}")).find(|id| !taken.contains(id.as_str())).unwrap_or_else(|| stem.to_string())
    }

    pub(super) fn push(&mut self, stem: &str, name: &str, operation: Operation) -> String {
        let id = self.fresh_id(stem);
        self.nodes.push(Node { id: id.clone(), name: name.into(), operation, appearance: Appearance::default() });
        id
    }

    /// A reference point at `at`, its axes the family's (Revit's Point Element on Ref. Level, its default work plane, for a
    /// point at height 0); its id.
    pub fn add_point(&mut self, at: P3) -> String {
        let plane = (at[2] == 0.).then_some(PlaneRef::Plane(REF_LEVEL));
        let host = Host::World { frame: Frame::at(at), plane };
        self.push("point", "Reference point", Operation::Point { host, transform: Transform::default() })
    }

    /// A reference point drawn on work plane `plane` where `at` falls square onto it, as `evaluation` has the points and
    /// `planes` the family's planes: on one of the family's planes, with its axes; on a point's plane, hosted on it (so it
    /// follows that point), at an offset in it. Its id.
    pub fn add_point_on(&mut self, plane: &WorkPlane, at: P3, evaluation: &Evaluation, planes: Planes) -> Result<String, String> {
        if !at.iter().all(|v| v.is_finite() && v.abs() <= 1e9) {
            return Err("The point would be out of range".into());
        }
        if self.nodes.len() >= super::MAX_NODES {
            return Err(format!("Adaptive family exceeds {} nodes", super::MAX_NODES));
        }
        match plane {
            WorkPlane::Plane(r) => {
                let f = Frame::from(planes.frame(r)?);
                let local = f.inverse_point(at);
                let frame = Frame { origin: f.point([local[0], local[1], 0.]), ..f };
                let host = Host::World { frame, plane: Some(*r) };
                Ok(self.push("point", "Reference point", Operation::Point { host, transform: Transform::default() }))
            }
            WorkPlane::Point { point, plane } => {
                let Some(Evaluated::Point { frame }) = evaluation.values.get(point.as_str()) else {
                    return Err(format!("`{point}` is not a point: its planes are no work plane"));
                };
                let local = plane_of(*frame, *plane).inverse_point(at);
                let offset = [Expr::Number(local[0]), Expr::Number(local[1]), Expr::Number(0.)];
                let host = Host::Plane { point: point.clone(), plane: *plane };
                Ok(self.push("point", "Hosted point", Operation::Point { host, transform: Transform { offset, ..Transform::default() } }))
            }
        }
    }

    /// The work plane point `id` was drawn on, Revit's Work Plane, if it has one.
    pub fn work_plane(&self, id: &str) -> Option<WorkPlane> {
        match &self.nodes.iter().find(|n| n.id == id)?.operation {
            Operation::Point { host: Host::World { plane: Some(r), .. }, .. } => Some(WorkPlane::Plane(*r)),
            Operation::Point { host: Host::Plane { point, plane }, .. } => Some(WorkPlane::Point { point: point.clone(), plane: *plane }),
            _ => None,
        }
    }

    /// A reference point hosted on curve `curve` at normalized parameter `t`, oriented along it; its id.
    pub fn add_hosted_point(&mut self, curve: &str, t: f64) -> Result<String, String> {
        if !self.is_curve(curve) {
            return Err(format!("`{curve}` is not a line"));
        }
        let location =
            CurveLocation { measurement: Measurement::NormalizedCurveParameter, value: Expr::Number(t.clamp(0., 1.)), from_end: false };
        let host = Host::Curve { curve: curve.into(), location, orientation: Default::default() };
        Ok(self.push("point", "Hosted point", Operation::Point { host, transform: Transform::default() }))
    }

    /// The next adaptive point's number: one more than the highest.
    pub fn next_number(&self) -> u32 {
        self.nodes
            .iter()
            .filter_map(|n| match &n.operation {
                Operation::Point { host: Host::Adaptive { number, .. }, .. } => Some(*number),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            // A file may number a point u32::MAX (`check` asks only that the numbers differ and none is 0): the next is that
            // number again, which `check` refuses as taken, and never wraps round to 0.
            .saturating_add(1)
    }

    /// Point `id` made a placement point, numbered next as Revit numbers them: in the order they are made adaptive. It is
    /// oriented to its host (where Revit orients a new one to the instance), so a panel's points on a surface stand square to
    /// it each where it is; a shape handle keeps its orientation. A point on the work plane or a shape handle keeps where it
    /// is; one already a placement point keeps its number. Its number.
    pub fn make_adaptive(&mut self, id: &str) -> Result<u32, String> {
        let number = self.next_number();
        let node = self.nodes.iter_mut().find(|n| n.id == id).ok_or_else(|| format!("No element `{id}`"))?;
        let Operation::Point { host, .. } = &mut node.operation else { return Err(format!("`{id}` is not a point")) };
        match *host {
            Host::Adaptive { number, .. } => Ok(number),
            Host::World { frame, .. } | Host::Handle { frame, .. } => {
                let orients = match *host {
                    Host::Handle { orients, .. } => orients,
                    _ => OrientsTo::Host,
                };
                *host = Host::Adaptive { number, frame, orients };
                node.name = format!("Adaptive point {number}");
                Ok(number)
            }
            _ => Err(format!("`{id}` is hosted: only a point on the work plane can be made adaptive")),
        }
    }

    /// An adaptive point (placement or shape handle) made a reference point on the work plane again, where it is; the points
    /// numbered after it close up.
    pub fn make_reference(&mut self, id: &str) -> Result<(), String> {
        let number = self.unnumber(id)?;
        let node = self.nodes.iter_mut().find(|n| n.id == id).ok_or_else(|| format!("No element `{id}`"))?;
        let Operation::Point { host, .. } = &mut node.operation else { return Err(format!("`{id}` is not a point")) };
        if let Host::Adaptive { frame, .. } | Host::Handle { frame, .. } = *host {
            *host = Host::World { frame, plane: None };
            node.name = "Reference point".into();
        }
        if number.is_none() {
            self.preview.handles.remove(id);
        }
        Ok(())
    }

    /// Point `id` made a shape handle (Revit's Shape Handle Point): no number, the placement points after it closing up.
    fn make_handle(&mut self, id: &str) -> Result<(), String> {
        self.unnumber(id)?;
        let node = self.nodes.iter_mut().find(|n| n.id == id).ok_or_else(|| format!("No element `{id}`"))?;
        let Operation::Point { host, .. } = &mut node.operation else { return Err(format!("`{id}` is not a point")) };
        match *host {
            Host::Handle { .. } => Ok(()),
            Host::World { frame, .. } | Host::Adaptive { frame, .. } => {
                let orients = match *host {
                    Host::Adaptive { orients, .. } => orients,
                    _ => OrientsTo::Host,
                };
                *host = Host::Handle { frame, orients, constrained: Default::default() };
                node.name = "Shape handle point".into();
                Ok(())
            }
            _ => Err(format!("`{id}` is hosted: only a point on the work plane can be made adaptive")),
        }
    }

    /// Takes point `id`'s number away, if it is a placement point, closing up the numbers after it and the test placement's
    /// frames, bindings and point hosts; the number it had.
    fn unnumber(&mut self, id: &str) -> Result<Option<u32>, String> {
        let node = self.nodes.iter().find(|n| n.id == id).ok_or_else(|| format!("No element `{id}`"))?;
        let Operation::Point { host: Host::Adaptive { number, .. }, .. } = node.operation else { return Ok(None) };
        for n in &mut self.nodes {
            if let Operation::Point { host: Host::Adaptive { number: k, .. }, .. } = &mut n.operation
                && *k > number
            {
                *k -= 1;
            }
        }
        self.preview = renumber(&self.preview, |k| match k.cmp(&number) {
            std::cmp::Ordering::Less => Some(k),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(k - 1),
        });
        Ok(Some(number))
    }

    /// What kind of point `id` is, Revit's Point; none if it is not a point.
    pub fn point_type(&self, id: &str) -> Option<PointType> {
        match &self.nodes.iter().find(|n| n.id == id)?.operation {
            Operation::Point { host: Host::Adaptive { .. }, .. } => Some(PointType::Placement),
            Operation::Point { host: Host::Handle { .. }, .. } => Some(PointType::ShapeHandle),
            Operation::Point { .. } => Some(PointType::Reference),
            _ => None,
        }
    }

    /// Point `id`'s number, if it is a placement point.
    pub fn number(&self, id: &str) -> Option<u32> {
        match &self.nodes.iter().find(|n| n.id == id)?.operation {
            Operation::Point { host: Host::Adaptive { number, .. }, .. } => Some(*number),
            _ => None,
        }
    }

    /// Point `id` made a reference point, a placement point or a shape handle, as Revit's Point does.
    pub fn set_point_type(&mut self, id: &str, kind: PointType) -> Result<(), String> {
        match kind {
            PointType::Reference => self.make_reference(id),
            PointType::Placement => self.make_adaptive(id).map(|_| ()),
            PointType::ShapeHandle => self.make_handle(id),
        }
    }

    /// Placement point `id` numbered `number`, as typing it in Revit does: the point that had it takes `id`'s, the two
    /// swapping (with their frames, bindings and point hosts in the test placement). Numbers run 1 to the number of placement
    /// points.
    pub fn set_number(&mut self, id: &str, number: u32) -> Result<(), String> {
        let from = self.number(id).ok_or_else(|| format!("`{id}` is not a placement point"))?;
        let count = self.next_number() - 1;
        if !(1..=count).contains(&number) {
            return Err(format!("Placement numbers run 1 to {count}"));
        }
        for n in &mut self.nodes {
            if let Operation::Point { host: Host::Adaptive { number: k, .. }, .. } = &mut n.operation {
                if n.id == id {
                    *k = number;
                } else if *k == number {
                    *k = from;
                }
            }
        }
        self.preview = renumber(&self.preview, |k| {
            Some(if k == from {
                number
            } else if k == number {
                from
            } else {
                k
            })
        });
        Ok(())
    }

    /// Its placement points' ids and numbers.
    fn numbers(&self) -> impl Iterator<Item = (&str, u32)> + '_ {
        self.nodes.iter().filter_map(|n| match &n.operation {
            Operation::Point { host: Host::Adaptive { number, .. }, .. } => Some((n.id.as_str(), *number)),
            _ => None,
        })
    }

    /// `placement`, a test placement of `old` (this definition before its points were renumbered or made something else),
    /// numbered as this definition numbers its points: each frame, binding and point host goes to the number its point has
    /// here, and those of points that are no longer placement points are left out, as are the shape handles of points that are
    /// no longer shape handles.
    pub fn renumbered(&self, old: &Definition, placement: &Placement) -> Placement {
        let was: BTreeMap<u32, &str> = old.numbers().map(|(id, k)| (k, id)).collect();
        let here: BTreeMap<&str, u32> = self.numbers().collect();
        let mut out = renumber(placement, |k| was.get(&k).and_then(|id| here.get(id)).copied());
        out.handles.retain(|id, _| self.point_type(id) == Some(PointType::ShapeHandle));
        out
    }

    /// While an instance is replayed in the family's document: the placement points and shape handles among `ids` and what
    /// moves with them (as [`Definition::move_elements`] takes them) that the test placement holds no frame of, held in it
    /// where they stand in `evaluation`, so that moving them moves the instance's frames and never the family's own.
    pub fn hold_in_placement(&mut self, ids: &[String], evaluation: &Evaluation) {
        let taken = self.closure(ids);
        let moving: BTreeSet<String> = self.free_points(&taken).map(|n| n.id.clone()).collect();
        let i = evaluation.instance;
        let Definition { nodes, preview, .. } = self;
        for n in nodes.iter().filter(|n| moving.contains(&n.id)) {
            match &n.operation {
                // Where the evaluation has it without a frame of its own: the family's.
                Operation::Point { host: Host::Adaptive { number, frame, .. }, .. } => {
                    preview.frames.entry(*number).or_insert(*frame);
                }
                // Where the family has it in the instance's axes.
                Operation::Point { host: Host::Handle { frame, .. }, .. } => {
                    let at = Frame { origin: i.point(frame.origin), x: i.vector(frame.x), y: i.vector(frame.y), z: i.vector(frame.z) };
                    preview.handles.entry(n.id.clone()).or_insert(at);
                }
                _ => {}
            }
        }
    }

    /// A line through `points` in order (two make a line, more a polyline, `closed` back to the first); its id.
    pub fn add_chain(&mut self, points: &[String], closed: bool) -> Result<String, String> {
        for p in points {
            if !self.nodes.iter().any(|n| &n.id == p && matches!(n.operation, Operation::Point { .. })) {
                return Err(format!("`{p}` is not a point"));
            }
        }
        match (points, closed) {
            ([a, b], false) => Ok(self.push("line", "Reference line", Operation::Line { a: a.clone(), b: b.clone() })),
            (_, _) if points.len() >= 2 && (!closed || points.len() >= 3) => {
                let name = if closed { "Closed profile" } else { "Reference line" };
                Ok(self.push("line", name, Operation::Polyline { points: points.to_vec(), closed }))
            }
            _ => Err("A line needs two points, a closed profile three".into()),
        }
    }

    /// Revit's Spline Through Points: a smooth curve through `points` in order (`closed`, back to the first); its id.
    pub fn add_spline(&mut self, points: &[String], closed: bool) -> Result<String, String> {
        for p in points {
            if !self.nodes.iter().any(|n| &n.id == p && matches!(n.operation, Operation::Point { .. })) {
                return Err(format!("`{p}` is not a point"));
            }
        }
        if points.len() < 2 || (closed && points.len() < 3) {
            return Err("A spline needs two points, a closed one three".into());
        }
        if points.len() > super::spline::MAX_POINTS {
            return Err(format!("A spline runs through at most {} points", super::spline::MAX_POINTS));
        }
        if self.nodes.len() >= super::MAX_NODES {
            return Err(format!("Adaptive family exceeds {} nodes", super::MAX_NODES));
        }
        Ok(self.push("spline", if closed { "Closed spline" } else { "Spline" }, Operation::Spline { points: points.to_vec(), closed }))
    }

    /// `profile` loaded into the family, for its sweeps; one of the same name is replaced, as Revit reloads a profile family.
    pub fn load_profile(&mut self, profile: LoadedProfile) -> Result<(), String> {
        profile.check()?;
        match self.profiles.iter().position(|p| p.name == profile.name) {
            Some(i) => self.profiles[i] = profile,
            None if self.profiles.len() >= super::sweep::MAX_PROFILES => {
                return Err(format!("A family has at most {} loaded profiles", super::sweep::MAX_PROFILES));
            }
            None => self.profiles.push(profile),
        }
        Ok(())
    }

    /// Loaded profile `name` taken out of the family; refused while a sweep carries it.
    pub fn unload_profile(&mut self, name: &str) -> Result<(), String> {
        let carries = |n: &&Node| matches!(&n.operation, Operation::Sweep { profile, section: None, .. } if profile == name);
        if let Some(n) = self.nodes.iter().find(carries) {
            return Err(format!("Sweep `{}` carries profile `{name}`: delete it first", n.id));
        }
        self.profiles.retain(|p| p.name != name);
        Ok(())
    }

    /// Revit's Sweep with a loaded profile: profile `profile` carried along line `path`; its id.
    pub fn add_sweep(&mut self, path: &str, profile: &str, void: bool) -> Result<String, String> {
        if !self.is_curve(path) {
            return Err(format!("`{path}` is not a line, for the sweep's path"));
        }
        if !self.profiles.iter().any(|p| p.name == profile) {
            return Err(format!("Profile `{profile}` isn't loaded into the family"));
        }
        let id = self.push(
            "form",
            if void { "Void sweep" } else { "Sweep" },
            Operation::Sweep { path: path.into(), profile: profile.into(), section: None },
        );
        if let Some(n) = self.nodes.last_mut() {
            n.appearance.void = void;
        }
        Ok(id)
    }

    /// Revit's Sweep with a sketched profile, the rail and the section picked apart: the curves `section` (joined end to end,
    /// [`super::chain`]), drawn in the family square to the rail, carried along the curves `rail`, as the sweep stands a loaded
    /// profile ([`super::sweep`]). A closed section makes a solid (`void`, a void), an open one a surface. Evaluated as it is
    /// made, and taken back with the evaluation's error when it fails (a section not square to the rail, of too many points or
    /// crossing itself). Its id. Evaluated with no parameter values and the project's axes the family's: a family whose points
    /// read its parameters makes it with [`Definition::add_sweep_section_in`].
    pub fn add_sweep_section(&mut self, rail: &[String], section: &[String], void: bool) -> Result<String, String> {
        self.add_sweep_section_in(&BTreeMap::new(), Frame::default(), rail, section, void)
    }

    /// As [`Definition::add_sweep_section`], evaluated with the type's parameter `values` and the project's axes `project` in
    /// the family's ([`Definition::evaluate_in`]), as the modelling view shows the family.
    pub fn add_sweep_section_in(
        &mut self,
        values: &BTreeMap<String, Val>,
        project: Frame,
        rail: &[String],
        section: &[String],
        void: bool,
    ) -> Result<String, String> {
        if rail.is_empty() {
            return Err("Pick the rail to sweep along: one or more lines that meet end to end".into());
        }
        if section.is_empty() {
            return Err("Pick the section to sweep: curves drawn square to the rail".into());
        }
        if rail.len() > super::MAX_NODES || section.len() > super::MAX_NODES {
            return Err(format!("A rail or a section joins at most {} curves", super::MAX_NODES));
        }
        let curve = |id: &String| self.is_curve(id);
        if let Some(id) = rail.iter().chain(section).find(|id| !curve(id)) {
            return Err(format!("`{id}` is not a line: a sweep's rail and section are lines, polylines, splines or Beziers"));
        }
        if let Some(both) = section.iter().find(|id| rail.contains(id)) {
            return Err(format!("`{both}` is picked as both rail and section: draw the section apart from the rail"));
        }
        let before = self.clone();
        let operation = Operation::Sweep { path: rail.into(), profile: String::new(), section: Some(section.into()) };
        let id = self.push_form(if void { "Void sweep" } else { "Sweep" }, operation, void);
        self.kept(before, vec![id.clone()], values, project).map(|_| id)
    }

    /// Revit's Swept Blend, the rail and the sections picked apart: the curves `sections`, split into the runs that meet end to
    /// end ([`super::chain`]), each a closed loop drawn in the family square to the rail, the curves `rail` (joined end to end,
    /// open); two to [`super::blend::MAX_SECTIONS`] of them. The form blends from each to the next in the order they stand
    /// along the rail ([`super::blend`]), a solid (`void`, a void). Evaluated as it is made, and taken back with the
    /// evaluation's error when it fails (a section not square to the rail or crossing itself, two standing at one point of the
    /// rail, too many points). Its id. Evaluated with no parameter values and the project's axes the family's: a family whose
    /// points read its parameters makes it with [`Definition::add_swept_blend_in`].
    pub fn add_swept_blend(&mut self, rail: &[String], sections: &[String], void: bool) -> Result<String, String> {
        self.add_swept_blend_in(&BTreeMap::new(), Frame::default(), rail, sections, void)
    }

    /// As [`Definition::add_swept_blend`], evaluated with the type's parameter `values` and the project's axes `project` in the
    /// family's ([`Definition::evaluate_in`]), as the modelling view shows the family.
    pub fn add_swept_blend_in(
        &mut self,
        values: &BTreeMap<String, Val>,
        project: Frame,
        rail: &[String],
        sections: &[String],
        void: bool,
    ) -> Result<String, String> {
        if rail.is_empty() {
            return Err("Pick the rail to blend along: one or more lines that meet end to end".into());
        }
        if sections.is_empty() {
            return Err("Pick the sections to blend: two or more closed loops drawn square to the rail".into());
        }
        if rail.len() > super::MAX_NODES || sections.len() > super::MAX_NODES {
            return Err(format!("A rail or the sections join at most {} curves", super::MAX_NODES));
        }
        let curve = |id: &String| self.is_curve(id);
        if let Some(id) = rail.iter().chain(sections).find(|id| !curve(id)) {
            return Err(format!("`{id}` is not a line: a swept blend's rail and sections are lines, polylines, splines or Beziers"));
        }
        if let Some(both) = sections.iter().find(|id| rail.contains(id)) {
            return Err(format!("`{both}` is picked as both rail and section: draw the sections apart from the rail"));
        }
        let mut seen = BTreeSet::new();
        if let Some(twice) = sections.iter().find(|id| !seen.insert(id.as_str())) {
            return Err(format!("`{twice}` is picked twice: pick each curve of the sections once"));
        }
        let groups = super::chain::groups(sections, &self.here(values, project))?;
        if let Some(g) = groups.iter().find(|g| !g.closed) {
            return Err(match (g.curves.as_slice(), g.gap) {
                ([one], _) => format!("`{one}` is open: a swept blend's sections are closed loops, so close it"),
                (_, Some(gap)) => format!("A section doesn't close: {}. Join its ends to make a loop", gap.describe()),
                _ => "A section doesn't close into a loop: a swept blend's sections are closed loops".into(),
            });
        }
        if groups.len() < 2 || groups.len() > super::blend::MAX_SECTIONS {
            return Err(super::blend::section_count(groups.len()));
        }
        let before = self.clone();
        let operation = Operation::SweptBlend { path: rail.into(), sections: groups.into_iter().map(|g| g.curves.into()).collect() };
        let id = self.push_form(if void { "Void swept blend" } else { "Swept blend" }, operation, void);
        self.kept(before, vec![id.clone()], values, project).map(|_| id)
    }

    /// Revit's Create Form from the curves selected, joined where they meet end to end ([`super::chain`]): one run of them
    /// extruded `depth` mm along its normal (closed, a solid; open, a surface), two or more lofted in the order selected. One
    /// open line alone makes none. Its id. Evaluated with no parameter values: see [`Definition::create_form_in`].
    pub fn create_form(&mut self, profiles: &[String], depth: f64, void: bool) -> Result<String, String> {
        self.create_form_in(&BTreeMap::new(), Frame::default(), profiles, depth, void)
    }

    /// As [`Definition::create_form`], evaluated with the type's parameter `values` and the project's axes `project` in the
    /// family's ([`Definition::evaluate_in`]).
    pub fn create_form_in(
        &mut self,
        values: &BTreeMap<String, Val>,
        project: Frame,
        profiles: &[String],
        depth: f64,
        void: bool,
    ) -> Result<String, String> {
        let curve = |id: &String| self.is_curve(id);
        if profiles.is_empty() {
            return Err("Select a closed profile, or two or more profiles".into());
        }
        if !profiles.iter().all(curve) {
            return Err("Select lines or profiles to make a form".into());
        }
        let groups = super::chain::groups(profiles, &self.here(values, project))?;
        match groups.as_slice() {
            [g] if !g.closed && g.curves.len() == 1 => {
                Err("One open line makes no form: select a closed profile, or two or more profiles".into())
            }
            [_] => self
                .add_extrusion_in(values, project, profiles, depth, void)?
                .into_iter()
                .next()
                .ok_or_else(|| "No form was made".to_string()),
            _ => self.add_loft_in(values, project, profiles, void),
        }
    }

    /// Whether `id` is a curve a form can be made of ([`Node::is_curve`]).
    fn is_curve(&self, id: &str) -> bool {
        self.nodes.iter().any(|n| n.id == id && n.is_curve())
    }

    /// The definition evaluated where the family has its points (its test placement) with parameter `values` and the project's
    /// axes `project` in the family's, as the modelling view shows it.
    fn here(&self, values: &BTreeMap<String, Val>, project: Frame) -> Evaluation {
        self.evaluate_in(values, &self.preview, project)
    }

    /// A form `operation` named `name`, solid or `void`; its id.
    fn push_form(&mut self, name: &str, operation: Operation, void: bool) -> String {
        let id = self.push("form", name, operation);
        if let Some(n) = self.nodes.last_mut() {
            n.appearance.void = void;
        }
        id
    }

    /// The forms `made` kept when the definition checks and each evaluates (with `values`, in `project`, as [`Definition::here`]);
    /// else the definition as it was (`before`) and why.
    fn kept(
        &mut self,
        before: Definition,
        made: Vec<String>,
        values: &BTreeMap<String, Val>,
        project: Frame,
    ) -> Result<Vec<String>, String> {
        let why = match self.check() {
            Err(e) => Some(e),
            Ok(()) => self.here(values, project).diagnostics.into_iter().find(|d| !d.warning && made.contains(&d.node)).map(|d| d.message),
        };
        match why {
            Some(message) => {
                *self = before;
                Err(message)
            }
            None => Ok(made),
        }
    }

    /// Revit's Create Form > Extrusion of the curves selected: each run of them that meets end to end extruded `depth` mm
    /// along its normal, a closed one a solid (`void`, a void), an open one a surface. Their ids, in the order of each run's
    /// first curve selected. Evaluated with no parameter values: see [`Definition::add_extrusion_in`].
    pub fn add_extrusion(&mut self, curves: &[String], depth: f64, void: bool) -> Result<Vec<String>, String> {
        self.add_extrusion_in(&BTreeMap::new(), Frame::default(), curves, depth, void)
    }

    /// As [`Definition::add_extrusion`], evaluated with the type's parameter `values` and the project's axes `project` in the
    /// family's ([`Definition::evaluate_in`]).
    pub fn add_extrusion_in(
        &mut self,
        values: &BTreeMap<String, Val>,
        project: Frame,
        curves: &[String],
        depth: f64,
        void: bool,
    ) -> Result<Vec<String>, String> {
        if !depth.is_finite() || depth.abs() < super::frame::EPS || depth.abs() > 1e9 {
            return Err("An extrusion's depth is a length other than 0, at most 1e9 mm".into());
        }
        let groups = super::chain::groups(curves, &self.here(values, project))?;
        if void && groups.iter().any(|g| !g.closed) {
            return Err("An open chain extrudes to a surface, and a void must be a closed solid: close the curves, or make it solid".into());
        }
        let before = self.clone();
        let made = groups
            .into_iter()
            .map(|g| {
                let operation = Operation::Extrude { chain: g.curves.into(), distance: Expr::Number(depth), direction: None };
                self.push_form(if void { "Void extrusion" } else { "Extrusion" }, operation, void)
            })
            .collect();
        self.kept(before, made, values, project)
    }

    /// The surface each closed run of the curves selected spans (a warped loop of four, its curved surface). An open run is
    /// refused, saying where it is open. Their ids, in the order of each run's first curve selected. Evaluated with no
    /// parameter values: see [`Definition::add_patch_in`].
    pub fn add_patch(&mut self, curves: &[String]) -> Result<Vec<String>, String> {
        self.add_patch_in(&BTreeMap::new(), Frame::default(), curves)
    }

    /// As [`Definition::add_patch`], evaluated with the type's parameter `values` and the project's axes `project` in the
    /// family's ([`Definition::evaluate_in`]).
    pub fn add_patch_in(&mut self, values: &BTreeMap<String, Val>, project: Frame, curves: &[String]) -> Result<Vec<String>, String> {
        let groups = super::chain::groups(curves, &self.here(values, project))?;
        if let Some(g) = groups.iter().find(|g| !g.closed) {
            return Err(match (g.curves.as_slice(), g.gap) {
                ([one], _) => format!("`{one}` is open: a patch needs curves that close into a loop"),
                (_, Some(gap)) => format!("The curves don't close: {}. Join their ends to make a patch", gap.describe()),
                _ => "The curves don't close into a loop: a patch needs one".into(),
            });
        }
        let before = self.clone();
        let made = groups.into_iter().map(|g| self.push_form("Patch", Operation::Patch { chain: g.curves.into() }, false)).collect();
        self.kept(before, made, values, project)
    }

    /// Revit's Create Form > Loft through the curves selected: each run of them that meets end to end a profile, in the order of
    /// each run's first curve selected; two or more, all closed (a solid, `void` a void) or all open (a surface). Its id.
    /// Evaluated with no parameter values: see [`Definition::add_loft_in`].
    pub fn add_loft(&mut self, curves: &[String], void: bool) -> Result<String, String> {
        self.add_loft_in(&BTreeMap::new(), Frame::default(), curves, void)
    }

    /// As [`Definition::add_loft`], evaluated with the type's parameter `values` and the project's axes `project` in the
    /// family's ([`Definition::evaluate_in`]).
    pub fn add_loft_in(&mut self, values: &BTreeMap<String, Val>, project: Frame, curves: &[String], void: bool) -> Result<String, String> {
        let groups = super::chain::groups(curves, &self.here(values, project))?;
        if groups.len() < 2 {
            return Err("A loft needs two or more profiles: select curves that make two runs or more, apart".into());
        }
        if groups.len() > super::geometry::MAX_LOFT_PROFILES {
            return Err(super::geometry::too_many_profiles(groups.len()));
        }
        let closed = groups[0].closed;
        if groups.iter().any(|g| g.closed != closed) {
            return Err("Profiles of a loft are all closed or all open: close the open ones, or select only open ones".into());
        }
        if void && !closed {
            return Err("Open profiles loft to a surface, and a void must be a closed solid: close the curves, or make it solid".into());
        }
        let before = self.clone();
        let operation = Operation::Loft { profiles: groups.into_iter().map(|g| g.curves.into()).collect() };
        let id = self.push_form(if void { "Void loft" } else { "Loft" }, operation, void);
        self.kept(before, vec![id.clone()], values, project).map(|_| id)
    }

    /// Revit's Create Form > Revolve: the curves `profile` (joined end to end, [`super::chain`]) turned all the way round the
    /// straight line `axis` (a line, or a polyline of two points), drawn in one plane with it and on one side of it ([`super::revolve`]).
    /// A closed profile makes a solid (`void`, a void), an open one a surface, or a solid when both its ends lie on the axis.
    /// Evaluated as it is made, and taken back with the evaluation's error when it fails (a profile crossing the axis, off its
    /// plane or crossing itself). Its id; its angles are then the node's `start` and `end`. Evaluated with no parameter values:
    /// see [`Definition::add_revolve_in`].
    pub fn add_revolve(&mut self, profile: &[String], axis: &str, void: bool) -> Result<String, String> {
        self.add_revolve_in(&BTreeMap::new(), Frame::default(), profile, axis, void)
    }

    /// As [`Definition::add_revolve`], evaluated with the type's parameter `values` and the project's axes `project` in the
    /// family's ([`Definition::evaluate_in`]).
    pub fn add_revolve_in(
        &mut self,
        values: &BTreeMap<String, Val>,
        project: Frame,
        profile: &[String],
        axis: &str,
        void: bool,
    ) -> Result<String, String> {
        if profile.is_empty() {
            return Err("Pick the profile to revolve: one or more curves that meet end to end".into());
        }
        if profile.len() > super::MAX_NODES {
            return Err(format!("A revolve's profile joins at most {} curves", super::MAX_NODES));
        }
        if let Some(id) = profile.iter().find(|id| !self.is_curve(id)) {
            return Err(format!("`{id}` is not a line: a revolve's profile is lines, polylines, splines or Beziers"));
        }
        if !self.is_curve(axis) {
            return Err(format!("`{axis}` is not a line: a revolve turns about a straight line, a line or a polyline of two points"));
        }
        if profile.iter().any(|id| id == axis) {
            return Err(format!("`{axis}` is picked as both profile and axis: draw the axis apart from the profile"));
        }
        let before = self.clone();
        let operation = Operation::Revolve {
            profile: profile.into(),
            axis: axis.to_string(),
            start: super::revolve::no_turn(),
            end: super::revolve::whole_turn(),
        };
        let id = self.push_form(if void { "Void revolve" } else { "Revolve" }, operation, void);
        self.kept(before, vec![id.clone()], values, project).map(|_| id)
    }

    /// Point `id` moved so it evaluates at `to`, as `evaluation` found it: on the work plane or adaptive, its frame (the test
    /// placement's, when that has one of its own, for an adaptive point); hosted on a point, its offset in the host's axes;
    /// on a line, the parameter of the place on it nearest `to`.
    pub fn move_point(&mut self, id: &str, evaluation: &Evaluation, to: P3) -> Result<(), String> {
        let from = evaluation.origin(id).ok_or_else(|| format!("`{id}` is not an evaluated point"))?;
        let by = sub(to, from);
        if !to.iter().all(|v| v.is_finite() && v.abs() <= 1e9) {
            return Err("The point would be out of range".into());
        }
        let node = self.nodes.iter_mut().find(|n| n.id == id).ok_or_else(|| format!("No element `{id}`"))?;
        let Operation::Point { host, transform } = &mut node.operation else { return Err(format!("`{id}` is not a point")) };
        match host {
            Host::World { frame, .. } => frame.origin = add(frame.origin, by),
            Host::Adaptive { number, frame, .. } => {
                // Moved off the divided surface's node it stood on, it lets go of it, as `adaptive_move` has it in the project; one
                // that stays where it is (the centre of a Rotate, a Move by nothing) keeps it.
                if norm(by) > 1e-6 {
                    self.preview.hosts.remove(number);
                }
                match self.preview.frames.get_mut(number) {
                    Some(f) => f.origin = add(f.origin, by),
                    None => frame.origin = add(frame.origin, by),
                }
            }
            // A shape handle the test placement holds no frame of stands where the instance's axes put its own: moved by `by`
            // in the placement, its own frame moves by `by` taken back through them.
            Host::Handle { frame, .. } => match self.preview.handles.get_mut(&node.id) {
                Some(f) => f.origin = add(f.origin, by),
                None => frame.origin = add(frame.origin, evaluation.instance.inverse_vector(by)),
            },
            Host::Frame { point } | Host::Plane { point, .. } => {
                let host = evaluation.values.get(point.as_str()).and_then(|v| match v {
                    Evaluated::Point { frame } => Some(*frame),
                    _ => None,
                });
                let host = host.ok_or("The host point did not evaluate")?;
                let local = [dot(by, host.x), dot(by, host.y), dot(by, host.z)];
                for (o, d) in transform.offset.iter_mut().zip(local) {
                    match o {
                        Expr::Number(n) => *n += d,
                        Expr::Formula(_) => return Err("An offset driven by a formula moves with its parameter".into()),
                    }
                }
            }
            Host::Curve { curve, location, .. } => {
                let Some(Evaluated::Curve { curve: c }) = evaluation.values.get(curve.as_str()) else {
                    return Err("The host line did not evaluate".into());
                };
                // The nearest of a fine run of places along it.
                let walk = c.walk();
                let t = (0..=512)
                    .map(|i| i as f64 / 512.)
                    .min_by(|a, b| norm(sub(walk.point(*a), to)).total_cmp(&norm(sub(walk.point(*b), to))))
                    .unwrap_or(0.);
                *location = CurveLocation { measurement: Measurement::NormalizedCurveParameter, value: Expr::Number(t), from_end: false };
            }
            _ => return Err("A point on a form's face, edge or vertex moves with the form".into()),
        }
        Ok(())
    }

    /// `ids` and everything they are built on (a line's points, a form's profile and its points, not a point's host): what Move,
    /// Copy and Rotate take.
    fn closure(&self, ids: &[String]) -> BTreeSet<String> {
        let mut out: BTreeSet<String> = BTreeSet::new();
        let mut todo: Vec<String> = ids.to_vec();
        while let Some(id) = todo.pop() {
            if let Some(n) = self.nodes.iter().find(|n| n.id == id)
                && out.insert(id)
                // A point is not built on its host: moved alone, it moves within it.
                && !matches!(n.operation, Operation::Point { .. })
            {
                todo.extend(n.dependencies().into_iter().map(String::from));
            }
        }
        out
    }

    /// [`Definition::closure`], with the points on a line or a form taken (hosted on a curve, a face, an edge or a vertex of it):
    /// a copy of a host brings what is on it. A point drawn on a taken point's plane or at its frame comes only if it is taken
    /// itself, as what is drawn on a copied plane does.
    fn copy_closure(&self, ids: &[String]) -> BTreeSet<String> {
        let mut out = self.closure(ids);
        loop {
            let more: Vec<String> = self
                .nodes
                .iter()
                .filter(|n| {
                    !out.contains(&n.id)
                        && matches!(&n.operation, Operation::Point {
                            host: Host::Curve { curve: h, .. } | Host::Face { form: h, .. } | Host::Edge { form: h, .. } | Host::Vertex { form: h, .. },
                            ..
                        } if out.contains(h))
                })
                .map(|n| n.id.clone())
                .collect();
            if more.is_empty() {
                return out;
            }
            out.extend(self.closure(&more));
        }
    }

    /// The points of `taken` that move themselves when it moves: those whose host is not taken too (a point hosted on a taken
    /// point comes with it) and that are not on a line or a form (they come with those).
    fn free_points<'a>(&'a self, taken: &'a BTreeSet<String>) -> impl Iterator<Item = &'a Node> + 'a {
        self.nodes.iter().filter(move |n| {
            taken.contains(&n.id)
                && match &n.operation {
                    Operation::Point { host, .. } => {
                        !matches!(host, Host::Curve { .. } | Host::Face { .. } | Host::Edge { .. } | Host::Vertex { .. })
                            && !n.dependencies().iter().any(|d| taken.contains(*d))
                    }
                    _ => false,
                }
        })
    }

    /// Revit's Move: `ids`, with what they are built on, moved `by` mm, as `evaluation` has them. A point hosted on another moves
    /// within its host (its offset changes); one on a line or a form moves with it.
    pub fn move_elements(&mut self, ids: &[String], by: P3, evaluation: &Evaluation) -> Result<(), String> {
        let taken = self.closure(ids);
        let moving: Vec<String> = self.free_points(&taken).map(|n| n.id.clone()).collect();
        for id in moving {
            let from = evaluation.origin(&id).ok_or_else(|| format!("`{id}` did not evaluate"))?;
            self.move_point(&id, evaluation, add(from, by))?;
        }
        Ok(())
    }

    /// Revit's Rotate: `ids`, with what they are built on, turned `degrees` about the axis through `centre` along `axis` (the
    /// work plane's normal), counterclockwise seen from where the axis points.
    pub fn rotate_elements(&mut self, ids: &[String], centre: P3, axis: P3, degrees: f64, evaluation: &Evaluation) -> Result<(), String> {
        let k = super::frame::unit(axis)?;
        let (sin, cos) = degrees.to_radians().sin_cos();
        let taken = self.closure(ids);
        let moving: Vec<String> = self.free_points(&taken).map(|n| n.id.clone()).collect();
        for id in moving {
            let from = evaluation.origin(&id).ok_or_else(|| format!("`{id}` did not evaluate"))?;
            // Rodrigues: v cos + (k x v) sin + k (k . v)(1 - cos), about the centre.
            let v = sub(from, centre);
            let kv = crate::view3d::cross(k, v);
            let turned = add(add(mul(v, cos), mul(kv, sin)), mul(k, dot(k, v) * (1. - cos)));
            self.move_point(&id, evaluation, add(centre, turned))?;
        }
        // A point moved keeps its axes, so a circle or an ellipse about one doesn't turn with it. Where it lies square to the
        // axis only an ellipse shows it, and its own rotation turns it; elsewhere the axes of the point it stands on turn.
        let mut turned: BTreeSet<String> = BTreeSet::new();
        let mut flat: Vec<(String, AxesOf, f64)> = Vec::new();
        for n in self.nodes.iter().filter(|n| taken.contains(&n.id)) {
            let (Operation::Circle { centre, plane, .. } | Operation::Ellipse { centre, plane, .. }) = &n.operation else { continue };
            let Some(Evaluated::Point { frame }) = evaluation.values.get(centre.as_str()) else { continue };
            let along = dot(super::plane_of(*frame, *plane).z, k);
            match self.axes_of(centre, &taken) {
                AxesOf::Turning => {}
                on if along.abs() >= 1. - 1e-9 => {
                    if matches!(n.operation, Operation::Ellipse { .. }) {
                        flat.push((n.id.clone(), on, along.signum()));
                    }
                }
                AxesOf::Own(id) => {
                    turned.insert(id);
                }
                AxesOf::Still => {
                    return Err(format!(
                        "`{}` stands in a plane of what its centre is on, which isn't turned with it: select that too",
                        n.name
                    ));
                }
            }
        }
        let about = |v: P3| add(add(mul(v, cos), mul(crate::view3d::cross(k, v), sin)), mul(k, dot(k, v) * (1. - cos)));
        for id in &turned {
            self.turn_axes(id, evaluation, &about);
        }
        for (id, on, way) in flat {
            // Its point's axes were turned for another curve on it: it has turned with them.
            if matches!(&on, AxesOf::Own(point) if turned.contains(point)) {
                continue;
            }
            let Some(n) = self.nodes.iter_mut().find(|n| n.id == id) else { continue };
            let Operation::Ellipse { rotation, .. } = &mut n.operation else { continue };
            match rotation {
                Expr::Number(r) => *r = (*r + degrees * way) % 360.,
                Expr::Formula(_) => return Err("A rotation driven by a formula turns with its parameter".into()),
            }
        }
        Ok(())
    }

    /// Whose axes point `id` has while `taken` is rotated: down through the points it is hosted on, those of the one that holds
    /// its own, or of the line or the form that one is on.
    fn axes_of(&self, id: &str, taken: &BTreeSet<String>) -> AxesOf {
        let mut at = id.to_string();
        // Hosts don't go round in a family that evaluated; the count is for one that didn't.
        for _ in 0..self.nodes.len() {
            let Some(Operation::Point { host, .. }) = self.nodes.iter().find(|n| n.id == at).map(|n| &n.operation) else { break };
            at = match host {
                Host::World { .. } | Host::Adaptive { .. } | Host::Handle { .. } => {
                    return if taken.contains(&at) { AxesOf::Own(at) } else { AxesOf::Still };
                }
                Host::Frame { point } | Host::Plane { point, .. } => point.clone(),
                Host::Curve { curve: on, .. }
                | Host::Face { form: on, .. }
                | Host::Edge { form: on, .. }
                | Host::Vertex { form: on, .. } => {
                    return if taken.contains(on) { AxesOf::Turning } else { AxesOf::Still };
                }
            };
        }
        AxesOf::Still
    }

    /// The axes of point `id`, on a work plane or adaptive, each turned by `about`: the test placement's, when that has its own.
    fn turn_axes(&mut self, id: &str, evaluation: &Evaluation, about: &dyn Fn(P3) -> P3) {
        let instance = evaluation.instance;
        let turn = |f: &mut Frame, inside: bool| {
            for axis in [&mut f.x, &mut f.y, &mut f.z] {
                *axis = if inside { instance.inverse_vector(about(instance.vector(*axis))) } else { about(*axis) };
            }
        };
        let Some(Operation::Point { host, .. }) = self.nodes.iter_mut().find(|n| n.id == id).map(|n| &mut n.operation) else { return };
        match host {
            Host::World { frame, .. } => turn(frame, false),
            Host::Adaptive { number, frame, .. } => turn(self.preview.frames.get_mut(number).unwrap_or(frame), false),
            Host::Handle { frame, .. } => match self.preview.handles.get_mut(id) {
                Some(f) => turn(f, false),
                None => turn(frame, true),
            },
            _ => {}
        }
    }

    /// `ids`, with what they are built on and the points on the lines and forms among them, copied and the copies
    /// moved `by` mm; an adaptive point copied is a new placement point, numbered next. A copy on a point, a line or a form that
    /// isn't copied stays on it: on a line, a face or an edge, at the place on it nearest where it goes; where that is its
    /// original's own place, no copy of it is made (an error where that leaves none). The copies' ids, in the order of the
    /// originals.
    pub fn copy_elements(&mut self, ids: &[String], by: P3, evaluation: &Evaluation) -> Result<Vec<String>, String> {
        self.copy_elements_with(ids, by, evaluation, true, None)
    }

    /// [`Definition::copy_elements`], with Keep Host: off (`keep_host` false), a copy on a point or a line that isn't copied
    /// lets go of it, a reference point moved the whole of `by` and drawn on `work_plane` (none: on no plane); one on a form's
    /// face, edge or vertex stays on it.
    pub fn copy_elements_with(
        &mut self,
        ids: &[String],
        by: P3,
        evaluation: &Evaluation,
        keep_host: bool,
        work_plane: Option<PlaneRef>,
    ) -> Result<Vec<String>, String> {
        if self.nodes.len() + ids.len() > super::MAX_NODES {
            return Err(format!("Adaptive family exceeds {} nodes", super::MAX_NODES));
        }
        let taken = self.copy_closure(ids);
        let originals: Vec<Node> = self.nodes.iter().filter(|n| taken.contains(&n.id)).cloned().collect();
        if self.nodes.len() + originals.len() > super::MAX_NODES {
            return Err(format!("Adaptive family exceeds {} nodes", super::MAX_NODES));
        }
        // New ids first, so references between the copies point at the copies.
        let mut names = std::collections::BTreeMap::new();
        for n in &originals {
            let stem: String = n.id.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
            let fresh = self.fresh_id(if stem.is_empty() { "copy" } else { &stem });
            self.nodes.push(Node {
                id: fresh.clone(),
                name: String::new(),
                operation: Operation::Line { a: String::new(), b: String::new() },
                appearance: Appearance::default(),
            });
            names.insert(n.id.clone(), fresh);
        }
        let rename = |id: &mut String| {
            if let Some(new) = names.get(id) {
                *id = new.clone();
            }
        };
        let mut made = Vec::new();
        for n in originals {
            let mut copy = n.clone();
            copy.id = names[&n.id].clone();
            match &mut copy.operation {
                Operation::Point { host, .. } => match host {
                    Host::Frame { point } | Host::Plane { point, .. } => rename(point),
                    Host::Curve { curve, .. } => rename(curve),
                    Host::Face { form, .. } | Host::Edge { form, .. } | Host::Vertex { form, .. } => rename(form),
                    Host::World { .. } | Host::Adaptive { .. } | Host::Handle { .. } => {}
                },
                Operation::Line { a, b } | Operation::Intersection { a, b, .. } => {
                    rename(a);
                    rename(b);
                }
                Operation::Polyline { points, .. } | Operation::Spline { points, .. } => points.iter_mut().for_each(rename),
                Operation::Bezier { points } => points.iter_mut().for_each(rename),
                Operation::Circle { centre, .. } | Operation::Ellipse { centre, .. } => rename(centre),
                Operation::Arc { start, through, end } => [start, through, end].into_iter().for_each(rename),
                Operation::Patch { chain } | Operation::Extrude { chain, .. } => chain.0.iter_mut().for_each(rename),
                Operation::Sweep { path, section, .. } => {
                    path.0.iter_mut().chain(section.iter_mut().flat_map(|s| s.0.iter_mut())).for_each(rename)
                }
                Operation::SweptBlend { path, sections } => {
                    path.0.iter_mut().chain(sections.iter_mut().flat_map(|s| s.0.iter_mut())).for_each(rename)
                }
                Operation::Loft { profiles } => profiles.iter_mut().flat_map(|c| c.0.iter_mut()).for_each(rename),
                Operation::Revolve { profile, axis, .. } => {
                    profile.0.iter_mut().for_each(rename);
                    rename(axis);
                }
            }
            if let Operation::Point { host: Host::Adaptive { number, .. }, .. } = &mut copy.operation {
                *number = 0;
            }
            if let Some(slot) = self.nodes.iter_mut().find(|m| m.id == copy.id) {
                *slot = copy;
            }
            made.push(names[&n.id].clone());
        }
        // A copied placement point takes the next number, in the order of the originals'.
        for id in &made {
            let next = self.next_number();
            if let Some(Node { operation: Operation::Point { host: Host::Adaptive { number, .. }, .. }, name, .. }) =
                self.nodes.iter_mut().find(|n| &n.id == id)
                && *number == 0
            {
                *number = next;
                *name = format!("Adaptive point {next}");
            }
        }
        // A copy of a point the test placement holds a frame of (a shape handle one it was dragged to) takes it, under its own
        // number or id, so it starts where the original is seen.
        for (was, id) in &names {
            let number_was = self.number(was);
            let Some(Node { operation: Operation::Point { host, .. }, .. }) = self.nodes.iter().find(|n| &n.id == id) else { continue };
            match host {
                Host::Adaptive { number, .. } => {
                    if let Some(f) = number_was.and_then(|k| self.preview.frames.get(&k)).copied() {
                        self.preview.frames.insert(*number, f);
                    }
                }
                Host::Handle { .. } => {
                    if let Some(f) = self.preview.handles.get(was).copied() {
                        self.preview.handles.insert(id.clone(), f);
                    }
                }
                _ => {}
            }
        }
        // Evaluated again on the axes `evaluation` takes for the project's, so the copies move as they were seen.
        let mut moved = self.evaluate_in(&evaluation.parameters, &self.preview, evaluation.project);
        if !keep_host {
            // Off their hosts before they move, so nothing of the host holds them back: each a reference point where its original is.
            for id in &made {
                let Some(node) = self.nodes.iter_mut().find(|n| &n.id == id) else { continue };
                let off = matches!(&node.operation, Operation::Point {
                    host: Host::Frame { point: h } | Host::Plane { point: h, .. } | Host::Curve { curve: h, .. }, ..
                } if !made.contains(h));
                if let (true, Some(Evaluated::Point { frame })) = (off, moved.values.get(id)) {
                    node.operation =
                        Operation::Point { host: Host::World { frame: *frame, plane: work_plane }, transform: Transform::default() };
                    node.name = "Reference point".into();
                }
            }
            moved = self.evaluate_in(&evaluation.parameters, &self.preview, evaluation.project);
        }
        self.move_elements(&made, by, &moved)?;
        // A copy on a line or a form that isn't copied comes with nothing that moves it: it goes along it, to the place nearest
        // where it goes, rather than stay on top of its original.
        let mut on_outside: Vec<String> = Vec::new();
        for id in &made {
            let Some(Operation::Point { host, .. }) = self.nodes.iter().find(|n| &n.id == id).map(|n| &n.operation) else { continue };
            match host {
                Host::Curve { curve, .. } if !made.contains(curve) => {
                    if let Some(from) = moved.origin(id) {
                        self.move_point(id, &moved, add(from, by))?;
                    }
                }
                Host::Face { form, .. } | Host::Edge { form, .. } | Host::Vertex { form, .. } if !made.contains(form) => {
                    self.slide_on_form(id, &moved, by);
                }
                _ => continue,
            }
            on_outside.push(id.clone());
        }
        // The family's frame of a copied placement point that took a test frame, and of a copied shape handle: the original's
        // own frame moved by `by` taken back through the instance's axes as `evaluation` has them, so the family has it beside
        // the original as it was seen (its offsets applied once, on top) and the placement points' best fit, the instance's axes,
        // stays as it was. A placement point with no test frame stands on its own frame, which `move_point` moved.
        let step = evaluation.instance.inverse_vector(by);
        let own = |nodes: &[Node], was: &str| {
            nodes.iter().find(|n| n.id == was).and_then(|n| match &n.operation {
                Operation::Point { host: Host::Adaptive { frame, .. } | Host::Handle { frame, .. }, .. } => Some(frame.origin),
                _ => None,
            })
        };
        let framed = &self.preview.frames;
        for (was, id) in &names {
            let Some(from) = own(&self.nodes, was) else { continue };
            let back = add(from, step);
            match self.nodes.iter_mut().find(|n| &n.id == id).map(|n| &mut n.operation) {
                Some(Operation::Point { host: Host::Adaptive { number, frame, .. }, .. }) if framed.contains_key(number) => {
                    frame.origin = back
                }
                Some(Operation::Point { host: Host::Handle { frame, .. }, .. }) => frame.origin = back,
                _ => {}
            }
        }
        // One whose host has no other place for it (put square off a line or a face) would be a second point on its original,
        // unseen: it isn't made, unless what is copied is built on it.
        if norm(by) > 1. && !on_outside.is_empty() {
            let after = self.evaluate_in(&evaluation.parameters, &self.preview, evaluation.project);
            on_outside.retain(|id| {
                let still = matches!((moved.origin(id), after.origin(id)), (Some(a), Some(b)) if norm(sub(a, b)) < 1.);
                still && !self.nodes.iter().any(|n| n.dependencies().contains(&id.as_str()))
            });
            self.nodes.retain(|n| !on_outside.contains(&n.id));
            made.retain(|id| !on_outside.contains(id));
            if made.is_empty() {
                return Err("A copy stays on its host, which has no other place for it there: copy it along the host".into());
            }
        }
        Ok(made)
    }

    /// Point `id`, on a face, an edge or a vertex of a form, taken `by` mm along that form to the place nearest where it goes:
    /// one on a face over that face, across the triangles it is drawn in; one on an edge along that edge; one on a vertex along
    /// the edges that meet there. It stays where it is where its host doesn't evaluate, or nothing nearer is found.
    fn slide_on_form(&mut self, id: &str, evaluation: &Evaluation, by: P3) {
        let Some(Operation::Point { host, .. }) = self.nodes.iter_mut().find(|n| n.id == id).map(|n| &mut n.operation) else { return };
        let (Ok(from), Host::Face { form, .. } | Host::Edge { form, .. } | Host::Vertex { form, .. }) =
            (evaluation.host_frame(host), &*host)
        else {
            return;
        };
        let Some(Evaluated::Form { mesh, .. }) = evaluation.values.get(form) else { return };
        let to = add(from.origin, by);
        match host {
            Host::Face { face, barycentric, .. } => {
                if let Some((k, at)) = mesh.nearest_on_face(*face, to) {
                    (*face, *barycentric) = (k, at.map(Expr::Number));
                }
            }
            Host::Edge { edge, parameter, .. } => {
                if let Some((k, t)) = mesh.nearest_on_edges(&mesh.edge_run(*edge), to) {
                    (*edge, *parameter) = (k, Expr::Number(t));
                }
            }
            Host::Vertex { form, topology, vertex } => {
                let all = mesh.edges();
                let mut runs: BTreeSet<usize> = BTreeSet::new();
                for k in mesh.drawn_edges().into_iter().filter(|k| all[*k].contains(vertex)) {
                    runs.extend(mesh.edge_run(k));
                }
                // On an edge now, unless the vertex is the nearest place still.
                if let Some((edge, t)) = mesh.nearest_on_edges(&runs, to)
                    && mesh.edge_frame(edge, t).is_ok_and(|f| norm(sub(f.origin, from.origin)) > 1e-6)
                {
                    *host = Host::Edge { form: form.clone(), topology: topology.clone(), edge, parameter: Expr::Number(t) };
                }
            }
            _ => {}
        }
    }

    /// `ids` deleted, with every element that depends on them (as Revit deletes a line with its points); what was deleted.
    pub fn remove(&mut self, ids: &[String]) -> Vec<String> {
        let mut gone: BTreeSet<String> = ids.iter().filter(|id| self.nodes.iter().any(|n| &n.id == *id)).cloned().collect();
        loop {
            let more: Vec<String> = self
                .nodes
                .iter()
                .filter(|n| !gone.contains(&n.id) && n.dependencies().iter().any(|d| gone.contains(*d)))
                .map(|n| n.id.clone())
                .collect();
            if more.is_empty() {
                break;
            }
            gone.extend(more);
        }
        let adaptive: Vec<String> = self
            .nodes
            .iter()
            .filter(|n| gone.contains(&n.id) && matches!(n.operation, Operation::Point { host: Host::Adaptive { .. }, .. }))
            .map(|n| n.id.clone())
            .collect();
        // Highest number first, so each closing-up leaves the others' numbers right.
        let mut adaptive: Vec<(u32, String)> = adaptive
            .into_iter()
            .filter_map(|id| match self.nodes.iter().find(|n| n.id == id).map(|n| &n.operation) {
                Some(Operation::Point { host: Host::Adaptive { number, .. }, .. }) => Some((*number, id)),
                _ => None,
            })
            .collect();
        adaptive.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (_, id) in adaptive {
            let _ = self.make_reference(&id);
        }
        self.nodes.retain(|n| !gone.contains(&n.id));
        gone.into_iter().collect()
    }
}

/// How far a form's faces turn, degrees, across an edge a drawing doesn't show, or an edge from one piece of it to the next: a
/// point goes over it as along one face, or one edge.
const TURNS: f64 = 20.;

/// Where a copied point goes along a form ([`Definition::slide_on_form`]). Edges are counted as [`Mesh::edges`] lists them.
impl Mesh {
    /// The faces at each edge, in the order of [`Mesh::edges`].
    fn faces_at_edges(&self) -> BTreeMap<(usize, usize), Vec<usize>> {
        let mut at: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        for (k, f) in self.faces.iter().enumerate() {
            for i in 0..3 {
                let (a, b) = (f[i], f[(i + 1) % 3]);
                at.entry((a.min(b), a.max(b))).or_default().push(k);
            }
        }
        at
    }

    /// Whether the faces at an edge make it one a drawing shows: they fold there, or it is an open border.
    fn folds_at(&self, faces: &[usize]) -> bool {
        let normal = |k: usize| {
            let [a, b, c] = self.faces[k].map(|i| self.vertices[i]);
            crate::view3d::cross(sub(b, a), sub(c, a))
        };
        match faces {
            [a, b] => !turns_gently(normal(*a), normal(*b)),
            _ => true,
        }
    }

    /// The edges a drawing shows, by their numbers: not the diagonals a flat face is split by.
    fn drawn_edges(&self) -> BTreeSet<usize> {
        self.faces_at_edges().values().enumerate().filter(|(_, faces)| self.folds_at(faces)).map(|(k, _)| k).collect()
    }

    /// The place nearest `to` on the face triangle `face` is part of, over the triangles it is drawn in: a triangle and the
    /// place on it, barycentric.
    fn nearest_on_face(&self, face: usize, to: P3) -> Option<(usize, P3)> {
        self.faces.get(face)?;
        let mut beside: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for faces in self.faces_at_edges().values().filter(|faces| !self.folds_at(faces)) {
            if let [a, b] = faces.as_slice() {
                beside.entry(*a).or_default().push(*b);
                beside.entry(*b).or_default().push(*a);
            }
        }
        let (mut taken, mut todo) = (BTreeSet::from([face]), vec![face]);
        let mut best: Option<(f64, usize, P3)> = None;
        while let Some(k) = todo.pop() {
            let corners = self.faces[k].map(|i| self.vertices[i]);
            let at = nearest_barycentric(corners, to);
            let place = add(add(mul(corners[0], at[0]), mul(corners[1], at[1])), mul(corners[2], at[2]));
            let far = norm(sub(place, to));
            if best.is_none_or(|(b, ..)| far < b - 1e-9) {
                best = Some((far, k, at));
            }
            todo.extend(beside.get(&k).into_iter().flatten().copied().filter(|n| taken.insert(*n)));
        }
        best.map(|(_, k, at)| (k, at))
    }

    /// Edge `edge` with the edges it runs on into, as the pieces of a curve do; a diagonal, which isn't drawn, alone.
    fn edge_run(&self, edge: usize) -> BTreeSet<usize> {
        let (edges, drawn) = (self.edges(), self.drawn_edges());
        let mut run = BTreeSet::from([edge]);
        if !drawn.contains(&edge) {
            return run;
        }
        let mut todo = vec![edge];
        while let Some(k) = todo.pop() {
            let Some(&[a, b]) = edges.get(k) else { continue };
            for (from, through) in [(a, b), (b, a)] {
                let way = sub(self.vertices[through], self.vertices[from]);
                for &n in &drawn {
                    let [c, d] = edges[n];
                    let on = match through {
                        v if v == c => d,
                        v if v == d => c,
                        _ => continue,
                    };
                    if turns_gently(way, sub(self.vertices[on], self.vertices[through])) && run.insert(n) {
                        todo.push(n);
                    }
                }
            }
        }
        run
    }

    /// The place nearest `to` on `run`'s edges: an edge, and how far along it, 0 to 1.
    fn nearest_on_edges(&self, run: &BTreeSet<usize>, to: P3) -> Option<(usize, f64)> {
        let edges = self.edges();
        let place = |k: &usize| {
            let [a, b] = edges.get(*k)?.map(|i| self.vertices[i]);
            let way = sub(b, a);
            let t = (dot(sub(to, a), way) / dot(way, way)).clamp(0., 1.);
            t.is_finite().then(|| (norm(sub(add(a, mul(way, t)), to)), *k, t))
        };
        run.iter().filter_map(place).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, k, t)| (k, t))
    }
}

/// Whether two directions are [`TURNS`] apart or less.
fn turns_gently(a: P3, b: P3) -> bool {
    dot(a, b) >= TURNS.to_radians().cos() * norm(a) * norm(b)
}

/// The place of triangle `[a, b, c]` nearest `p`, barycentric: none negative, summing to 1.
fn nearest_barycentric([a, b, c]: [P3; 3], p: P3) -> P3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d00, d01, d11, d20, d21) = (dot(ab, ab), dot(ab, ac), dot(ac, ac), dot(ap, ab), dot(ap, ac));
    let area = d00 * d11 - d01 * d01;
    let (v, w) = ((d11 * d20 - d01 * d21) / area, (d00 * d21 - d01 * d20) / area);
    if v >= 0. && w >= 0. && v + w <= 1. {
        return [(1. - v - w).max(0.), v, w];
    }
    // Outside it: on the nearest of its sides.
    let side = |p0: P3, p1: P3| {
        let way = sub(p1, p0);
        let t = (dot(sub(p, p0), way) / dot(way, way)).clamp(0., 1.);
        (norm(sub(add(p0, mul(way, t)), p)), t)
    };
    let ((x, s), (y, t), (z, u)) = (side(a, b), side(b, c), side(c, a));
    if x <= y && x <= z {
        [1. - s, s, 0.]
    } else if y <= z {
        [0., 1. - t, t]
    } else {
        [u, 0., 1. - u]
    }
}

impl Placement {
    /// Frame `number` moved so its origin is `to`, its axes kept.
    pub fn moved(&self, number: u32, to: P3) -> Result<Placement, String> {
        let mut out = self.clone();
        let frame = out.frames.get_mut(&number).ok_or_else(|| format!("No adaptive point {number}"))?;
        frame.origin = to;
        frame.checked()?;
        Ok(out)
    }
}

/// Where the arrow of axis `axis` (0 x, 1 y, 2 z) of a move gizmo at `at` ends, `length` mm long.
pub fn gizmo_end(at: P3, axis: usize, length: f64) -> P3 {
    add(at, mul(std::array::from_fn(|i| if i == axis { 1. } else { 0. }), length))
}
