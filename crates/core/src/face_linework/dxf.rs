//! Place the visible strokes of an imported DXF in a face's developed coordinates.

use std::sync::Arc;

use super::{MAX_CURVE_POINTS, MAX_CURVES};
use crate::cad::Cad;
use crate::curves::Curve;
use crate::dxf::Shape;
use crate::face::{Chart, Surface};
use crate::geom::P2;
use crate::model::{CAD_SCALE, Element, Id, MAX_COORD, Model, TOL, coord, heading};
use crate::view3d::{cross, dot};

/// A CAD import's drawing and visible strokes, ready to place without reading files or changing the model.
#[derive(Clone, Debug, PartialEq)]
pub struct DxfPlacement {
    /// The import's millimetres per drawing unit.
    pub scale: f64,
    /// The import's rotation in degrees.
    pub angle: f64,
    /// Visible entities without strokes, before scale-specific cleanup.
    pub skipped: usize,
    origin: P2,
    cad: Cad,
    strokes: Arc<[usize]>,
}

impl DxfPlacement {
    /// Read the drawing and layer mask of CAD import `id` from the project.
    pub fn new(m: &Model, id: Id) -> Result<Self, String> {
        let Some(Element::CadImport(import)) = m.elements.get(id) else {
            return Err(format!("element {id} is not a CAD import"));
        };
        let cad = m.cads.get(&import.cad).ok_or_else(|| format!("the project holds no CAD drawing named `{}`", import.cad))?;
        let mut strokes = Vec::new();
        let mut points = 0;
        let mut skipped = 0;
        for (i, e) in cad.dxf().entities.iter().enumerate().filter(|(_, e)| cad.shows(e, &import.hidden)) {
            points += match &e.shape {
                Shape::Line(..) | Shape::Arc { .. } => 2,
                Shape::Polyline { pts, .. } => pts.len(),
                Shape::Circle { .. } => 1,
                Shape::Point(_) | Shape::Text { .. } | Shape::Fill { .. } => {
                    skipped += 1;
                    continue;
                }
            };
            if strokes.len() >= MAX_CURVES || points > MAX_CURVE_POINTS {
                return Err(format!(
                    "DXF placement can hold up to {MAX_CURVES} curves and {MAX_CURVE_POINTS} curve points; hide layers with strokes you don't need"
                ));
            }
            strokes.push(i);
        }
        if strokes.is_empty() {
            return Err("the CAD import has no visible linework to place".into());
        }
        Ok(Self { scale: import.scale, angle: import.angle, skipped, origin: import.origin, cad: cad.clone(), strokes: strokes.into() })
    }

    /// Keep the import's plan rotation on plan faces. Elevation faces start unrotated.
    pub fn default_angle(&self, chart: &Chart) -> f64 {
        if matches!(chart.surface, Surface::Plan { .. }) { self.angle } else { 0.0 }
    }

    /// Visible entities that would be omitted at this scale. For an invalid scale, only the scale-independent
    /// omissions are counted. The placement itself still checks the chosen scale and transformed coordinates.
    pub fn skipped_at_scale(&self, scale: f64) -> usize {
        if !CAD_SCALE.contains(&scale) {
            return self.skipped;
        }
        let tolerance = (TOL / scale).powi(2);
        self.skipped
            + self
                .shapes()
                .filter(|shape| match shape {
                    Shape::Line(a, b) => near(*a, *b, tolerance),
                    Shape::Polyline { pts, closed } => {
                        let mut kept = polyline_candidates(pts, tolerance).filter_map(|(p, keep)| keep.then_some(p));
                        if *closed {
                            let Some(first) = kept.next() else { return true };
                            !kept.skip(1).any(|p| !near(first, p, tolerance))
                        } else {
                            kept.nth(1).is_none()
                        }
                    }
                    Shape::Circle { r, .. } => r * scale <= TOL,
                    Shape::Arc { r, start, end, .. } => arc_stroke(r * scale, *start, *end).is_none(),
                    Shape::Point(_) | Shape::Text { .. } | Shape::Fill { .. } => false,
                })
                .count()
    }

    /// Place the drawing's origin at `at` on the developed chart and return its curves and total omitted entities.
    /// `scale` is mm per drawing unit and `angle` turns counter-clockwise as seen from outside the face.
    pub fn place(&self, chart: &Chart, at: P2, scale: f64, angle: f64) -> Result<(Vec<Curve>, usize), String> {
        if !at.is_finite() || at.0.abs().max(at.1.abs()) > MAX_COORD {
            return Err(format!("DXF placement needs an anchor within {MAX_COORD} mm"));
        }
        if !CAD_SCALE.contains(&scale) {
            return Err(format!("DXF placement scale must be from {} to {} mm per drawing unit", CAD_SCALE.start(), CAD_SCALE.end()));
        }
        coord("DXF placement angle", angle)?;

        let (right, up) = match chart.surface {
            // A cap chart is in world plan coordinates, even on a rotated host or a slope.
            Surface::Plan { up, .. } => (if up { 1.0 } else { -1.0 }, 1.0),
            _ => {
                let frame = chart.frame(at);
                let up = frame.y[2].signum();
                let handedness = dot(cross(frame.x, frame.y), frame.normal).signum();
                (up * handedness, up)
            }
        };
        let east = heading(angle);
        let displace = |p: P2| {
            let q = east * p.0 + east.perp() * p.1;
            P2(q.0 * right, q.1 * up)
        };
        let place = |p: P2| within_bounds(at + displace((p - self.origin) * scale), 0.0);
        let tolerance = (TOL / scale).powi(2);
        let mut curves = Vec::with_capacity(self.strokes.len());
        let mut skipped = self.skipped;
        for shape in self.shapes() {
            let curve = match shape {
                Shape::Line(a, b) => {
                    let (start, end) = (place(*a)?, place(*b)?);
                    (!near(*a, *b, tolerance)).then(|| Curve::line(start, end))
                }
                Shape::Polyline { pts, closed } => {
                    let mut points = Vec::with_capacity(pts.len());
                    let mut end = 0;
                    let first = pts.first().copied();
                    for (p, keep) in polyline_candidates(pts, tolerance) {
                        let placed = place(p)?;
                        if keep {
                            points.push(placed);
                            // Trim any trailing vertices within tolerance of a closed loop's first vertex.
                            if !*closed || points.len() == 1 || first.is_some_and(|a| !near(a, p, tolerance)) {
                                end = points.len();
                            }
                        }
                    }
                    points.truncate(end);
                    (points.len() >= if *closed { 3 } else { 2 }).then_some(Curve::Poly { points, arcs: Vec::new(), closed: *closed })
                }
                Shape::Circle { c, r } => {
                    let radius = r * scale;
                    let centre = within_bounds(place(*c)?, radius)?;
                    (radius > TOL).then_some(Curve::Circle { centre, radius })
                }
                Shape::Arc { c, r, start, end } => {
                    let radius = r * scale;
                    let centre = within_bounds(place(*c)?, radius)?;
                    arc_stroke(radius, *start, *end).map(|curve| curve.map(|q| centre + displace(q)))
                }
                Shape::Point(_) | Shape::Text { .. } | Shape::Fill { .. } => continue,
            };
            if let Some(curve) = curve {
                curves.push(curve);
            } else {
                skipped += 1;
            }
        }
        if curves.is_empty() {
            return Err("the CAD import has no visible linework long enough to place at this scale".into());
        }
        super::check_curves("DXF placement", &curves)?;
        Ok((curves, skipped))
    }

    /// Place only the curves when the omitted-entity count is not needed.
    pub fn curves(&self, chart: &Chart, at: P2, scale: f64, angle: f64) -> Result<Vec<Curve>, String> {
        self.place(chart, at, scale, angle).map(|(curves, _)| curves)
    }

    fn shapes(&self) -> impl Iterator<Item = &Shape> {
        let entities = &self.cad.dxf().entities;
        self.strokes.iter().filter_map(|&i| entities.get(i).map(|entity| &entity.shape))
    }
}

fn within_bounds(centre: P2, radius: f64) -> Result<P2, String> {
    if centre.is_finite() && radius.is_finite() && centre.0.abs().max(centre.1.abs()) + radius <= MAX_COORD {
        Ok(centre)
    } else {
        Err(format!("DXF placement reaches beyond {MAX_COORD} mm"))
    }
}

fn near(a: P2, b: P2, tolerance_squared: f64) -> bool {
    let delta = a - b;
    delta.dot(delta) <= tolerance_squared
}

fn polyline_candidates(points: &[P2], tolerance_squared: f64) -> impl Iterator<Item = (P2, bool)> + '_ {
    let mut last = None;
    points.iter().copied().map(move |p| {
        let keep = last.is_none_or(|q| !near(p, q, tolerance_squared));
        if keep {
            last = Some(p);
        }
        (p, keep)
    })
}

fn arc_stroke(radius: f64, start: f64, end: f64) -> Option<Curve> {
    let sweep = end - start;
    // The DXF reader represents coincident angles as a full turn.
    if sweep >= 360.0 - 1e-12 {
        return (radius > TOL).then_some(Curve::Circle { centre: P2(0.0, 0.0), radius });
    }
    let (a, b) = (heading(start) * radius, heading(end) * radius);
    let chord = a.dist(b);
    if chord <= super::EPS {
        return None;
    }
    let curve = Curve::arc(a, b, sweep);
    if chord > TOL || curve.points().windows(2).map(|w| w[0].dist(w[1])).sum::<f64>() > TOL { Some(curve) } else { None }
}
