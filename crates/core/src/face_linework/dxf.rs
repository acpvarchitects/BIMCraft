//! Place the visible strokes of an imported DXF in a face's developed coordinates.

use std::sync::Arc;

use crate::cad::Cad;
use crate::curves::Curve;
use crate::dxf::Shape;
use crate::face::{Chart, Surface};
use crate::geom::P2;
use crate::model::{CAD_SCALE, Element, Id, MAX_COORD, MAX_POINTS, Model, coord, heading};
use crate::view3d::{cross, dot};

/// A CAD import's drawing and visible strokes, ready to place without reading files or changing the model.
#[derive(Clone, Debug, PartialEq)]
pub struct DxfPlacement {
    /// The import's millimetres per drawing unit.
    pub scale: f64,
    /// The import's rotation in degrees.
    pub angle: f64,
    /// Visible entities that do not draw strokes here.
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
            if points > MAX_POINTS {
                return Err(format!("DXF placement can hold up to {MAX_POINTS} curve points; hide layers with strokes you don't need"));
            }
            strokes.push(i);
        }
        if strokes.is_empty() {
            return Err("the CAD import has no visible linework to place".into());
        }
        Ok(Self { scale: import.scale, angle: import.angle, skipped, origin: import.origin, cad: cad.clone(), strokes: strokes.into() })
    }

    /// Place the drawing's origin at `at` on the developed chart. `scale` is mm per drawing unit and `angle`
    /// turns counter-clockwise in degrees as seen from outside the face.
    pub fn curves(&self, chart: &Chart, at: P2, scale: f64, angle: f64) -> Result<Vec<Curve>, String> {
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
        let place = |p: P2| at + displace((p - self.origin) * scale);
        let entities = &self.cad.dxf().entities;
        let curves = self
            .strokes
            .iter()
            .filter_map(|&i| {
                Some(match &entities.get(i)?.shape {
                    Shape::Line(a, b) => Curve::line(place(*a), place(*b)),
                    Shape::Polyline { pts, closed } => {
                        let mut points: Vec<_> = pts.iter().copied().map(place).collect();
                        points.dedup();
                        if *closed && points.len() > 1 && points.first() == points.last() {
                            points.pop();
                        }
                        Curve::Poly { points, arcs: Vec::new(), closed: *closed }
                    }
                    Shape::Circle { c, r } => Curve::Circle { centre: place(*c), radius: r * scale },
                    Shape::Arc { c, r, start, end } => {
                        let (centre, radius, sweep) = (place(*c), r * scale, end - start);
                        // The reader represents coincident arc angles as a full turn.
                        if sweep >= 360.0 - 1e-12 {
                            Curve::Circle { centre, radius }
                        } else {
                            Curve::arc(heading(*start) * radius, heading(*end) * radius, sweep).map(|q| centre + displace(q))
                        }
                    }
                    Shape::Point(_) | Shape::Text { .. } | Shape::Fill { .. } => return None,
                })
            })
            .collect::<Vec<_>>();
        super::check_curves("DXF placement", &curves)?;
        Ok(curves)
    }
}
