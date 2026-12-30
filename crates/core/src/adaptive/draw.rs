//! The project's Draw panel's shapes drawn in an adaptive family, as Revit's family editor draws them: Rectangle, Inscribed
//! Polygon, Circle, Center-ends Arc and Ellipse on the work plane. A circle and an ellipse are one curve about a point at their
//! centre, an arc one through three points ([`super::conic`]); the rest is of the other two. The geometry is the project's (`crate::draw::make`, and through it `curves::polygon`), worked out
//! in the work plane's axes; what the family keeps of it is points and lines. Each corner is a reference point made as Point
//! Element makes one (`Definition::add_point_on`): on a family plane, free in its axes; on a point's plane, hosted on that
//! plane, so the whole shape follows the point and its turns. A line runs from each corner to the next, sharing it, so the
//! forms take the lines as one closed loop (`chain::groups`). A point clicked on the work plane is the corner there; one
//! clicked off it gives a new corner where it falls on the plane, as Point Element does. All or nothing: every place is worked
//! out and checked before anything is added, so a shape that can't be made changes nothing. Detail:
//! [adaptive families](../../../../docs/areas/adaptive-families.md#the-draw-panels-shapes).

use super::frame::norm;
use super::{Definition, Evaluated, Evaluation, Frame, JOIN_TOL, MAX_NODES, Operation, Plane, WorkPlane, plane_of};
use crate::curves::Curve;
use crate::draw::{self, Options, Shape};
use crate::family::{Expr, Planes};
use crate::geom::P2;
use crate::model::{MAX_COORD, TOL};
use crate::view3d::{P3, cross, dot};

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

/// How far apart the ways two planes face may be (the sine of the angle between them) for one to lie in the other.
const PARALLEL: f64 = 1e-9;

/// A shape worked out on the work plane, before anything is added: the plane's axes, the clicks where they fall on it, and the
/// project's curves they make there.
struct Laid {
    frame: Frame,
    placed: Vec<Placed>,
    made: Vec<Curve>,
}

impl Laid {
    /// Where `q`, in the plane's axes, is in the family.
    fn on(&self, q: P2) -> P3 {
        self.frame.point([q.0, q.1, 0.])
    }
}

/// `shape` of `clicks` worked out on `plane`, or why it can't be made.
fn lay(
    shape: Shape,
    plane: &WorkPlane,
    clicks: &[Click],
    options: &Options,
    evaluation: &Evaluation,
    planes: Planes,
) -> Result<Laid, String> {
    let frame = axes(plane, evaluation, planes)?;
    let options = flat(options);
    let wanted = shape.clicks(&options);
    if clicks.len() != wanted {
        return Err(format!("{} takes {wanted} clicks here, not {}", what(shape), clicks.len()));
    }
    let placed = clicks.iter().map(|c| place(c, &frame, evaluation)).collect::<Result<Vec<Placed>, String>>()?;
    let at: Vec<P2> = placed.iter().map(|p| p.at).collect();
    let made = draw::make(shape, &at, &options, None).ok_or_else(|| match shape {
        Shape::Rectangle => format!("A rectangle needs its corners more than {TOL} mm apart along both of the work plane's axes"),
        Shape::Circle => format!("A circle needs a radius of more than {TOL} mm, within range"),
        Shape::CentreArc => format!("An arc needs its start and its end more than {TOL} mm from its centre, and apart"),
        Shape::Ellipse => format!("An ellipse needs both its radii more than {TOL} mm, within range"),
        _ => format!("A polygon needs its sides more than {TOL} mm long, within range"),
    })?;
    Ok(Laid { frame, placed, made })
}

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

/// What it is called where a message begins.
fn what(shape: Shape) -> &'static str {
    match shape {
        Shape::Rectangle => "A rectangle",
        Shape::Circle => "A circle",
        Shape::CentreArc => "An arc",
        Shape::Ellipse => "An ellipse",
        _ => "A polygon",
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

    /// Revit's Circle on work plane `plane`: about the centre clicked first, through the second click; with `options.radius`, the
    /// centre alone. A point at its centre, none on it. Its id, alone in the list.
    pub fn add_circle(
        &mut self,
        plane: &WorkPlane,
        clicks: &[Click],
        options: &Options,
        evaluation: &Evaluation,
        planes: Planes,
    ) -> Result<Vec<String>, String> {
        let laid = lay(Shape::Circle, plane, clicks, options, evaluation, planes)?;
        let Some(Curve::Circle { radius, .. }) = laid.made.first() else { return Err("The circle could not be worked out".into()) };
        let radius = Expr::Number(*radius);
        self.all_or_nothing(|d| {
            let (centre, plane, _) = d.centre_on(plane, &laid, evaluation, planes)?;
            Ok(vec![d.push_curve("circle", "Circle", Operation::Circle { centre, plane, radius })?])
        })
    }

    /// Revit's Center-ends Arc on work plane `plane`: about the centre clicked first, from the second click the shorter way round
    /// to where the third lies from the centre. A point at each end and one half way along, which it runs through, and none at
    /// the centre. Its id, alone in the list.
    pub fn add_arc(&mut self, plane: &WorkPlane, clicks: &[Click], evaluation: &Evaluation, planes: Planes) -> Result<Vec<String>, String> {
        let laid = lay(Shape::CentreArc, plane, clicks, &Options::default(), evaluation, planes)?;
        let Some(arc) = laid.made.first().filter(|c| c.segments().first().is_some_and(|s| s.radius().is_some())) else {
            return Err("An arc needs its end off the line from its centre to its start".into());
        };
        let (from, to) = arc.domain();
        // Its ends are the points clicked there; the one between them is always its own.
        let ends = laid.placed.get(1..).unwrap_or_default();
        let clicked = |at: P2| ends.iter().filter(|p| p.at.dist(at) <= ON_PLANE).find_map(|p| p.point.clone());
        let places = [(arc.start(), clicked(arc.start())), (arc.at((from + to) / 2.), None), (arc.end(), clicked(arc.end()))];
        self.all_or_nothing(|d| {
            let mut ids = Vec::with_capacity(3);
            for (at, clicked) in &places {
                ids.push(match clicked {
                    Some(id) => id.clone(),
                    None => d.add_point_on(plane, laid.on(*at), evaluation, planes)?,
                });
            }
            let Ok([start, through, end]) = <[String; 3]>::try_from(ids) else { return Err("The arc could not be worked out".into()) };
            Ok(vec![d.push_curve("arc", "Arc", Operation::Arc { start, through, end })?])
        })
    }

    /// Revit's Ellipse on work plane `plane`: about the centre clicked first, its first axis to the second click, its other as far
    /// as the third lies from the first. A point at its centre, none on it. Its id, alone in the list.
    pub fn add_ellipse(
        &mut self,
        plane: &WorkPlane,
        clicks: &[Click],
        evaluation: &Evaluation,
        planes: Planes,
    ) -> Result<Vec<String>, String> {
        let laid = lay(Shape::Ellipse, plane, clicks, &Options::default(), evaluation, planes)?;
        let Some(Curve::Ellipse { radii, angle, .. }) = laid.made.first() else { return Err("The ellipse could not be worked out".into()) };
        let (sin, cos) = angle.to_radians().sin_cos();
        let along = laid.frame.vector([cos, sin, 0.]);
        let radii = radii.map(Expr::Number);
        self.all_or_nothing(|d| {
            let (centre, plane, axes) = d.centre_on(plane, &laid, evaluation, planes)?;
            // Its first axis in the axes of its centre's plane, which may be turned from the work plane's.
            let turn = dot(along, axes.y).atan2(dot(along, axes.x)).to_degrees();
            let rotation = Expr::Number(if turn.abs() < 1e-9 { 0. } else { turn });
            Ok(vec![d.push_curve("ellipse", "Ellipse", Operation::Ellipse { centre, plane, radii, rotation })?])
        })
    }

    /// What `make` adds, all of it, or when it fails none.
    fn all_or_nothing(&mut self, make: impl FnOnce(&mut Self) -> Result<Vec<String>, String>) -> Result<Vec<String>, String> {
        let before = self.nodes.len();
        let made = make(self);
        if made.is_err() {
            self.nodes.truncate(before);
        }
        made
    }

    /// Curve `operation` named `name`, its id `stem` and a number; refused past the most a family holds.
    fn push_curve(&mut self, stem: &str, name: &str, operation: Operation) -> Result<String, String> {
        if self.nodes.len() >= MAX_NODES {
            return Err(format!("Adaptive family exceeds {MAX_NODES} nodes"));
        }
        Ok(self.push(stem, name, operation))
    }

    /// The point `laid`'s first click is the centre of a curve at, which of its planes lies in the work plane, and that plane's
    /// axes: the point clicked, when one of its planes does (the work plane itself, where it is one of that point's); else a new
    /// one there on the work plane.
    fn centre_on(
        &mut self,
        plane: &WorkPlane,
        laid: &Laid,
        evaluation: &Evaluation,
        planes: Planes,
    ) -> Result<(String, Plane, Frame), String> {
        let first = laid.placed.first().ok_or("Click the centre first")?;
        if let Some(id) = &first.point
            && let Some(Evaluated::Point { frame }) = evaluation.values.get(id)
        {
            let own = match plane {
                WorkPlane::Point { point, plane } if point == id => Some(*plane),
                _ => [Plane::Xy, Plane::Xz, Plane::Yz].into_iter().find(|p| norm(cross(plane_of(*frame, *p).z, laid.frame.z)) <= PARALLEL),
            };
            if let Some(own) = own {
                return Ok((id.clone(), own, plane_of(*frame, own)));
            }
        }
        let at = laid.on(first.at);
        Ok((self.add_point_on(plane, at, evaluation, planes)?, Plane::Xy, laid.frame))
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
        let Laid { frame, placed, made: sides } = lay(shape, plane, clicks, options, evaluation, planes)?;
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
            return Err(format!("{} there would be out of range", what(shape)));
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
/// `options` as they are: its sides, each from one corner to the next, or the pieces its curve is drawn with, as
/// [`Definition::add_rectangle`] and the others make them; while they would make nothing, the straight lines from each click to the next and on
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
    let mut out = Vec::new();
    for c in draw::preview(shape, &at, cursor, &flat(options), None) {
        // As drawn: a side is one piece, a circle, an arc or an ellipse many.
        out.extend(c.points().windows(2).map(|w| [on(w[0]), on(w[1])]));
    }
    out
}
