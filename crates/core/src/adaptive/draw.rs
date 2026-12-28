//! The project's Draw panel's shapes drawn in an adaptive family, as Revit's family editor draws them: Rectangle and Inscribed
//! Polygon on the work plane. The geometry is the project's (`crate::draw::make`, and through it `curves::polygon`), worked out
//! in the work plane's axes; what the family keeps of it is points and lines. Each corner is a reference point made as Point
//! Element makes one (`Definition::add_point_on`): on a family plane, free in its axes; on a point's plane, hosted on that
//! plane, so the whole shape follows the point and its turns. A line runs from each corner to the next, sharing it, so the
//! forms take the lines as one closed loop (`chain::groups`). A point clicked on the work plane is the corner there; one
//! clicked off it gives a new corner where it falls on the plane, as Point Element does. All or nothing: every place is worked
//! out and checked before anything is added, so a shape that can't be made changes nothing. Detail:
//! [adaptive families](../../../../docs/areas/adaptive-families.md#the-draw-panels-shapes).

use super::{Definition, Evaluation, Frame, JOIN_TOL, MAX_NODES, WorkPlane};
use crate::curves::Curve;
use crate::draw::{self, Options, Shape};
use crate::family::Planes;
use crate::geom::P2;
use crate::model::{MAX_COORD, TOL};
use crate::view3d::P3;

/// A click of a shape being drawn: on a point of the family, or at a place (on the work plane, or off it: where it falls on
/// the plane counts).
#[derive(Clone, Debug, PartialEq)]
pub enum Click {
    Point(String),
    At(P3),
}

/// A click where it falls on the work plane, in the plane's axes, and the point clicked when that lies on the plane.
struct Placed {
    at: P2,
    point: Option<String>,
}

/// How far off the work plane a point clicked may lie and still be a corner on it, mm: the tolerance curves join within.
const ON_PLANE: f64 = JOIN_TOL;

/// Whether every coordinate of `p` is a number within the model's range.
fn in_range(p: P3) -> bool {
    p.iter().all(|v| v.is_finite() && v.abs() <= MAX_COORD)
}

/// The work plane's axes, as `evaluation` has the points and `planes` the family's planes.
fn axes(plane: &WorkPlane, evaluation: &Evaluation, planes: Planes) -> Result<Frame, String> {
    plane.frame(evaluation, planes).ok_or_else(|| "The work plane is not there: choose another in Placement Plane".to_string())
}

/// Click `c` on the work plane of axes `frame`, as `evaluation` has the family's points.
fn place(c: &Click, frame: &Frame, evaluation: &Evaluation) -> Result<Placed, String> {
    let (at, point) = match c {
        Click::Point(id) => (evaluation.origin(id).ok_or_else(|| format!("`{id}` is not a point"))?, Some(id)),
        Click::At(p) => (*p, None),
    };
    if !in_range(at) {
        return Err("The point would be out of range".into());
    }
    let local = frame.inverse_point(at);
    let point = point.filter(|_| local[2].abs() <= ON_PLANE).cloned();
    Ok(Placed { at: P2(local[0], local[1]), point })
}

/// What it is called in a message.
fn what(shape: Shape) -> &'static str {
    match shape {
        Shape::Rectangle => "rectangle",
        _ => "polygon",
    }
}

/// The options a shape takes here: the Options Bar's, with no Offset (its corners are where they are clicked).
fn flat(options: &Options) -> Options {
    Options { offset: 0., ..*options }
}

impl Definition {
    /// Revit's Rectangle on work plane `plane`, `evaluation` as the family's points are and `planes` the family's planes: four
    /// lines between the two opposite corners clicked, its sides along the plane's axes, and a point at each corner. Its
    /// lines' ids, in order round from the first corner.
    pub fn add_rectangle(
        &mut self,
        plane: &WorkPlane,
        clicks: &[Click],
        evaluation: &Evaluation,
        planes: Planes,
    ) -> Result<Vec<String>, String> {
        self.add_closed(Shape::Rectangle, plane, clicks, &Options::default(), evaluation, planes)
    }

    /// Revit's Inscribed Polygon on work plane `plane`: `options.sides` lines (from 3 to `draw::MAX_SIDES`, fewer taken as 3
    /// and more as the most, as the project's Options Bar takes them) round the centre clicked first, a corner at the second
    /// click; with `options.radius`, the centre alone, a corner that far along the plane's X. A point at each corner, and none
    /// at the centre. Its lines' ids, in order round from that corner.
    pub fn add_polygon(
        &mut self,
        plane: &WorkPlane,
        clicks: &[Click],
        options: &Options,
        evaluation: &Evaluation,
        planes: Planes,
    ) -> Result<Vec<String>, String> {
        self.add_closed(Shape::Inscribed, plane, clicks, options, evaluation, planes)
    }

    /// `shape` of `clicks` on `plane`: a point at each corner (a point clicked there on the plane, else a new one), then a line
    /// from each corner to the next; nothing added unless all of it is.
    fn add_closed(
        &mut self,
        shape: Shape,
        plane: &WorkPlane,
        clicks: &[Click],
        options: &Options,
        evaluation: &Evaluation,
        planes: Planes,
    ) -> Result<Vec<String>, String> {
        let frame = axes(plane, evaluation, planes)?;
        let options = flat(options);
        let wanted = shape.clicks(&options);
        if clicks.len() != wanted {
            return Err(format!("A {} takes {wanted} clicks here, not {}", what(shape), clicks.len()));
        }
        let placed = clicks.iter().map(|c| place(c, &frame, evaluation)).collect::<Result<Vec<Placed>, String>>()?;
        let at: Vec<P2> = placed.iter().map(|p| p.at).collect();
        let sides = draw::make(shape, &at, &options, None).ok_or_else(|| match shape {
            Shape::Rectangle => format!("A rectangle needs its corners more than {TOL} mm apart along both of the work plane's axes"),
            _ => format!("A polygon needs its sides more than {TOL} mm long, within range"),
        })?;
        // Its corners in order round, where each side starts: on the plane, and the point clicked there, if one was.
        let corners: Vec<(P3, Option<String>)> = sides
            .iter()
            .map(|side| {
                let c = side.start();
                let clicked = placed.iter().filter(|p| p.at.dist(c) <= ON_PLANE).find_map(|p| p.point.clone());
                (frame.point([c.0, c.1, 0.]), clicked)
            })
            .collect();
        if !corners.iter().all(|(p, _)| in_range(*p)) {
            return Err(format!("The {} would be out of range", what(shape)));
        }
        let new = corners.iter().filter(|(_, clicked)| clicked.is_none()).count() + corners.len();
        if self.nodes.len() + new > MAX_NODES {
            return Err(format!("Adaptive family exceeds {MAX_NODES} nodes"));
        }
        let before = self.nodes.len();
        let made = self.push_closed(plane, &corners, evaluation, planes);
        if made.is_err() {
            self.nodes.truncate(before);
        }
        made
    }

    /// A point at each of `corners` none was clicked at, on `plane`, then a line from each corner to the next: the lines' ids.
    fn push_closed(
        &mut self,
        plane: &WorkPlane,
        corners: &[(P3, Option<String>)],
        evaluation: &Evaluation,
        planes: Planes,
    ) -> Result<Vec<String>, String> {
        let mut ids = Vec::with_capacity(corners.len());
        for (at, clicked) in corners {
            ids.push(match clicked {
                Some(id) => id.clone(),
                None => self.add_point_on(plane, *at, evaluation, planes)?,
            });
        }
        let n = ids.len();
        (0..n).map(|k| self.add_chain(&[ids[k].clone(), ids[(k + 1) % n].clone()], false)).collect()
    }
}

/// What a click at `cursor` would make of `shape` on work plane `plane`, `clicks` made before it and the Options Bar's
/// `options` as they are: its sides, each from one corner to the next, as [`Definition::add_rectangle`] and
/// [`Definition::add_polygon`] make them; while they would make nothing, the straight lines from each click to the next and on
/// to the cursor, as the project's Draw panel shows them (`crate::draw::preview`). Nothing when the plane or a point clicked
/// is gone, or the cursor is at no place.
pub fn shape_outline(
    shape: Shape,
    plane: &WorkPlane,
    clicks: &[Click],
    cursor: P3,
    options: &Options,
    evaluation: &Evaluation,
    planes: Planes,
) -> Vec<[P3; 2]> {
    let Ok(frame) = axes(plane, evaluation, planes) else { return Vec::new() };
    let pointer = Click::At(cursor);
    let Ok(placed) = clicks.iter().chain([&pointer]).map(|c| place(c, &frame, evaluation)).collect::<Result<Vec<Placed>, String>>() else {
        return Vec::new();
    };
    let mut at: Vec<P2> = placed.iter().map(|p| p.at).collect();
    let Some(cursor) = at.pop() else { return Vec::new() };
    let on = |q: P2| frame.point([q.0, q.1, 0.]);
    draw::preview(shape, &at, cursor, &flat(options), None).iter().map(|c: &Curve| [on(c.start()), on(c.end())]).collect()
}
