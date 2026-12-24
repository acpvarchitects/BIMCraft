//! Turn a measured patch into an ordinary division. The saved sketch is a snapshot of the survey.

use super::relief::{self, Cell, ON_BENT};
use super::{AREA_EPS, Breakdown, ON_PLANE, Seen, signed_area, survey_face};
use crate::divide::{self, Cut, Frame, MAX_LINE_POINTS, MIN_SEGMENT, Outcome, Piece, Recipe, Side, THIN};
use crate::face::{Chart, FaceId, Surface};
use crate::geom::{self, P2};
use crate::model::{Element, Id, Model};
use crate::parts::BuildingPart;
use crate::survey_area::SurveyArea;
use crate::view3d::{P3, add, cross, dot, mul, sub, unit};
use crate::walls;
use bimcraft_i18n::ui_msg;

/// How far a surveyed face may depart from the mean plane of a cut to a depth, as a share of the depth: the cut's floor is
/// flat, so this is how uneven the depth comes out. A choice, not a limit of the geometry.
const UNEVEN: f64 = 0.05;

/// A cut made ready, and on a host that bends what a cut to a depth must take, mm³, give or take `slack`.
struct Planned {
    cut: Cut,
    volume: Option<f64>,
    slack: f64,
    face: FaceId,
}

impl Planned {
    fn new(frame: Frame, points: Vec<P2>, depth: Option<f64>, face: FaceId, bends: bool) -> Self {
        // The plane is the mean of the face over the outline, so what is above it makes up for what is below. A division joins
        // points nearer than its shortest edge, which moves the outline by as much.
        let volume = depth.filter(|_| bends).map(|depth| signed_area(&points).abs() * depth);
        let edge = MIN_SEGMENT * geom::perimeter(&points) * depth.unwrap_or(0.0);
        let slack = 1.0 + 1e-5 * volume.unwrap_or(0.0) + edge;
        Self { cut: Cut::Sketch { frame, points, closed: true, depth }, volume, slack, face }
    }

    /// The cut made on the Part's solid as it is now.
    fn made(&self, m: &Model, part: Id) -> Result<Outcome, String> {
        let Some(Element::Part(target)) = m.elements.get(part) else { return Err("select a Part to cut".into()) };
        let recipe = Recipe { cuts: vec![self.cut.clone().into()], offsets: Vec::new() };
        let outcome = divide::divide(&m.part_solid(target)?, &recipe).map_err(|why| why.to_string())?;
        self.proven(m, target, &outcome)?;
        Ok(outcome)
    }

    /// Whether the piece inside holds the outline to its depth: the nominal thickness of a layer or a wall that bends says
    /// little, and a cut that comes out at the back over some of the outline only is no error of the division's. Square to a
    /// slope, a cut also runs out of the Part at the edge of the face it leans over (the top, a sill, a mitre), and holds a
    /// little less for it: that is no reason to refuse it.
    fn proven(&self, m: &Model, target: &BuildingPart, outcome: &Outcome) -> Result<(), String> {
        let Some(volume) = self.volume else { return Ok(()) };
        let inside: Vec<_> = outcome.pieces.iter().filter(|p| p.key.0.last().is_some_and(|step| step.side == Side::Inside)).collect();
        let held = inside.iter().map(|p| p.volume).sum::<f64>();
        if held < volume - self.slack && self.out_at_the_back(m, target, &inside) {
            return Err(through());
        }
        if held > volume + self.slack {
            return Err("the face folds over itself under this outline, so the cut would take more than the survey. Use a smaller \
                        outline"
                .into());
        }
        Ok(())
    }

    /// Whether some of the Part's back is left on the pieces `inside`, which end at the cut's floor otherwise.
    fn out_at_the_back(&self, m: &Model, target: &BuildingPart, inside: &[&Piece]) -> bool {
        let Cut::Sketch { frame, points, depth: Some(depth), .. } = &self.cut else { return false };
        let floor = |tri: &[P3; 3]| tri.iter().all(|p| (dot(sub(*p, frame.origin), frame.normal) + depth).abs() <= ON_BENT);
        let behind = behind(m, target, self.face, frame.normal);
        let normal = |tri: &[P3; 3]| cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
        let area = |tri: &[P3; 3]| dot(normal(tri), normal(tri)).sqrt() / 2.0;
        let back = inside.iter().flat_map(|piece| &piece.mesh).filter(|tri| !floor(tri) && behind(tri)).map(area).sum::<f64>();
        back > MIN_SEGMENT * geom::perimeter(points)
    }
}

/// Whether a triangle lies on the back of a Part.
type Behind = Box<dyn Fn(&[P3; 3]) -> bool>;

/// Which triangles lie on the back of a Part, seen from the `face` it is cut from, which looks along `normal`. Behind a wall's
/// side that is the other face of its layer, told by where it lay before the wall was bent, since a mitre or the head of an
/// opening may look away from the face as well. Behind an end, a top or a bottom it is what looks the opposite way.
fn behind(m: &Model, target: &BuildingPart, face: FaceId, normal: P3) -> Behind {
    if !matches!(face, FaceId::Exterior | FaceId::Interior) {
        return Box::new(move |tri| {
            let n = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
            dot(n, normal) < -0.99 * dot(n, n).sqrt()
        });
    }
    let wall = m.elements.id(target.host).and_then(|id| Some((id, m.wall(id)?)));
    let (Some((id, w)), Ok(layer)) = (wall, m.part_layer(target)) else { return Box::new(|_| true) };
    let bounds = walls::boundaries(m, w);
    let band = match layer {
        Some((k, _)) => (bounds.get(k), bounds.get(k + 1)),
        None => (bounds.first(), bounds.last()),
    };
    let (Some(&outer), Some(&inner)) = band else { return Box::new(|_| true) };
    let back = if face == FaceId::Exterior { inner } else { outer };
    // Near a corner that slid a solid may stand a little off where its layer's face is worked out to be.
    let near = ((outer - inner).abs() * 0.01).max(ON_BENT);
    let (axis, shaper) = (walls::Axis::of(w), m.wall_shaper(id));
    Box::new(move |tri| {
        tri.iter().all(|p| {
            let q = shaper.as_ref().map_or(*p, |s| s.unbent(*p));
            (axis.project(P2(q[0], q[1])).1 - back).abs() <= near
        })
    })
}

/// Why the user cannot cut this share. The division itself still checks the complete solid on execution.
pub fn cut_reason(m: &Model, area: &SurveyArea, breakdown: &Breakdown, part: Id) -> Option<String> {
    // Only the single eligible share reaches the division. Let the same engine check depth,
    // skinny pieces and cuts enclosing the entire solid before enabling the action.
    plan(m, area, breakdown, part).and_then(|planned| planned.made(m, part)).err()
}

/// The survey's outline as a cut of `part`. On a host that bends a cut to a depth is tried first, so what it can't do is
/// refused before anything changes.
pub(crate) fn survey_cut(m: &Model, area: &SurveyArea, breakdown: &Breakdown, part: Id) -> Result<Cut, String> {
    let planned = plan(m, area, breakdown, part)?;
    if planned.volume.is_some() {
        planned.made(m, part)?;
    }
    Ok(planned.cut)
}

fn through() -> String {
    ui_msg!("The survey depth reaches through the Part. Use a smaller depth or clear it for a through cut.").into()
}

fn crosses() -> String {
    ui_msg!("The outline crosses an opening or a host edge. Keep the cut inside the face.").into()
}

fn off_plane() -> String {
    ui_msg!("The survey outline must lie in the plane of the Part face.").into()
}

fn too_many_points() -> String {
    format!("simplify the survey outline to at most {MAX_LINE_POINTS} points before cutting")
}

/// A sketch uses orthonormal coordinates seen from outside. A chart can run the other way
/// (the interior of a wall), or use horizontal distances on a slope. Convert through model space.
fn plan(m: &Model, area: &SurveyArea, breakdown: &Breakdown, part: Id) -> Result<Planned, String> {
    let Some(Element::Part(target)) = m.elements.get(part) else {
        return Err(format!("select a Part to cut. Element {part} is not a Part"));
    };
    if target.host != area.host || target.excluded || !breakdown.shares.iter().any(|s| s.part == part) {
        return Err(format!("Part {part} does not cover this survey area on its host face"));
    }
    if target.parent.is_some() || target.division.is_some() || !m.part_divisions(part).is_empty() {
        return Err(ui_msg!("Select an undivided Part to preserve the existing division.").into());
    }
    if !area.holes.is_empty() {
        return Err(ui_msg!("A Part cut needs a single outline without holes.").into());
    }
    if area.outline.len() > MAX_LINE_POINTS {
        return Err(too_many_points());
    }
    let (chart, seen) = survey_face(m, area)?;
    let bends = !matches!(seen, Seen::Flat { bends: false, .. });
    let tolerance = if bends { relief::slack(&chart, area, breakdown.net_mm2) } else { AREA_EPS.max(breakdown.net_mm2 * 1e-10) };
    if breakdown.shares.len() != 1 || breakdown.uncovered_mm2 > tolerance {
        return Err(ui_msg!("The whole survey outline must lie on one exposed Part.").into());
    }

    let shallow = || match area.depth {
        Some(depth) if depth < THIN => Err(format!("the survey depth must be at least {THIN} mm to cut a Part")),
        _ => Ok(()),
    };
    let face = match &seen {
        Seen::Flat { plane, .. } => plane,
        Seen::Relief { out, off, start, across } => {
            let anchor = *area.outline.first().ok_or("the survey area has no outline")?;
            let cells = relief::patch_of(m, area, &chart, &seen, anchor)?.cells;
            let whole = signed_area(&area.outline).abs();
            let on_face = cells.iter().map(|cell| signed_area(&cell.ring).abs()).sum::<f64>();
            if (whole - on_face).abs() > relief::slack_of(geom::perimeter(&area.outline), whole) {
                return Err(crosses());
            }
            shallow()?;
            let at = chart.point(anchor);
            let square = *across * *out;
            let nominal = P2(at[0], at[1]) - *across * ((P2(at[0], at[1]) - *start).dot(*across) - off);
            let side = Nominal { at: [nominal.0, nominal.1, at[2]], along: across.perp() * -1.0, square, anchor };
            return match area.depth {
                None => side.through(area, &chart),
                Some(depth) => side.to_depth(area, &chart, &cells, depth),
            };
        }
    };
    // A clipped patch may have a hole, touch another layer or extend beyond a joined end.
    // The one-ring sketch must never silently include material outside the measured patch.
    if (signed_area(&area.outline).abs() * face.stretch - breakdown.net_mm2).abs() > tolerance {
        return Err(crosses());
    }
    shallow()?;
    if !bends
        && matches!(area.face, FaceId::Exterior | FaceId::Interior)
        && let (Some(depth), Some(thickness)) = (area.depth, m.part_thickness(target))
        && depth >= thickness
    {
        return Err(through());
    }
    // Project the whole ring onto the same plane, even at a slab boundary shared with a void.
    let frame = facing(face.origin, face.normal);
    let axes = frame.axes()?;
    let mut points = Vec::with_capacity(area.outline.len());
    for &uv in &area.outline {
        let world = match &chart.surface {
            Surface::Plan { pieces, .. } => {
                let (_, plane) = pieces.first().ok_or("the survey face has no plane")?;
                [uv.0, uv.1, plane.at(uv)]
            }
            _ => chart.point(uv),
        };
        let (point, distance) = axes.local(world);
        if distance.abs() > ON_PLANE {
            return Err(off_plane());
        }
        points.push(point);
    }
    Ok(Planned::new(frame, points, area.depth, area.face, bends))
}

/// A plane on a face, with an x that is never along its normal.
fn facing(origin: P3, normal: P3) -> Frame {
    let x = if normal[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    Frame { origin, x, normal }
}

/// The plumb side a wall with a batter or a survey's points would have without them: its point at the anchor, the way `u`
/// runs, and the way it looks. The real face is so far out of it at each `(u, v)`.
struct Nominal {
    at: P3,
    along: P2,
    square: P2,
    anchor: P2,
}

impl Nominal {
    /// Through the Part level and square to the wall, as the outline is drawn: the face stands over the plumb side as a
    /// ground over its map, so the cut meets it exactly along the outline however it bends.
    fn through(&self, area: &SurveyArea, chart: &Chart) -> Result<Planned, String> {
        let frame = facing(self.at, [self.square.0, self.square.1, 0.0]);
        let axes = frame.axes()?;
        let points = area.outline.iter().map(|&uv| axes.local(chart.point(uv)).0).collect();
        Ok(Planned::new(frame, points, None, area.face, true))
    }

    /// Square to the mean plane of the patch, which on one slope is the face itself. The floor of the cut is flat, so a patch
    /// that departs too far from the plane is refused.
    fn to_depth(&self, area: &SurveyArea, chart: &Chart, cells: &[Cell], depth: f64) -> Result<Planned, String> {
        // Out of the face, as long as the face is larger there than `(u, v)`.
        let out = |cell: &Cell| -> P3 {
            let level = self.square - self.along * cell.plane.g.0;
            [level.0, level.1, -cell.plane.g.1]
        };
        let sum = cells.iter().fold([0.0; 3], |sum, cell| add(sum, mul(out(cell), signed_area(&cell.ring).abs())));
        let normal = unit(sum);
        if cells.iter().any(|cell| dot(out(cell), normal) < 0.5 * cell.stretch) {
            return Err(off_plane());
        }
        // How far off the plane through the nominal point each corner of the patch is: between them the face is flat.
        let level = |cell: &Cell, q: P2| {
            let out = self.along * q.0 + self.square * cell.plane.at(q + self.anchor);
            dot([out.0, out.1, q.1], normal)
        };
        let (mut held, mut over, mut lo, mut hi) = (0.0, 0.0, f64::INFINITY, f64::NEG_INFINITY);
        for cell in cells {
            let Some(&first) = cell.ring.first() else { continue };
            let seen = dot(out(cell), normal);
            for (a, b) in geom::ring_edges(&cell.ring) {
                let off = [first, a, b].map(|q| level(cell, q));
                let under = signed_area(&[first, a, b]).abs() * seen;
                held += under * off.iter().sum::<f64>() / 3.0;
                over += under;
                lo = lo.min(off[1]);
                hi = hi.max(off[1]);
            }
        }
        let mean = held / over;
        let relief = (hi - mean).max(mean - lo);
        if !relief.is_finite() {
            return Err(off_plane());
        }
        if relief > UNEVEN * depth {
            return Err(format!(
                "the face departs {relief:.1} mm from a plane under this outline, too much for an even cut {depth} mm deep. Clear \
                 the depth to cut through the Part, or outline a flatter area"
            ));
        }
        let frame = facing(add(self.at, mul(normal, mean)), normal);
        let axes = frame.axes()?;
        // Bent where the face bends, so that the rim lies on it.
        let points: Vec<P2> = chart.lift(&area.outline, f64::INFINITY).into_iter().map(|p| axes.local(p).0).collect();
        if points.len() > MAX_LINE_POINTS {
            return Err(too_many_points());
        }
        Ok(Planned::new(frame, points, Some(depth), area.face, true))
    }
}
