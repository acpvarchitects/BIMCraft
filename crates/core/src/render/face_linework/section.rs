//! Project a face drawing along a section's line and trim it to the visible surface.

use super::{Geometry, bounds, overlaps, paint, surface_geometry};
use crate::face::{Chart, Surface};
use crate::face_linework::FaceLinework;
use crate::geom::{self, P2};
use crate::graphics::Look;
use crate::model::{Element, Id, Model, Section};
use crate::render::Drawing;
use crate::survey_area::{Frame, inside};
use crate::view3d::{P3, dot};

const EDGE_EPSILON: f64 = 1e-8;

fn drawings<'a>(m: &'a Model, look: &'a Look) -> impl Iterator<Item = (Id, &'a FaceLinework)> {
    m.rare("facelinework").into_iter().filter(|id| look.shows(*id)).filter_map(|id| match m.elements.get(id) {
        Some(Element::FaceLinework(a)) => Some((id, a)),
        _ => None,
    })
}

/// Keep the same geometry for finding foreground solids and painting the overlay. A section
/// snapshot may be painted many times as view annotations change.
pub(in crate::render) struct Prepared {
    id: Id,
    chart: Chart,
    geometry: Geometry,
    pub(in crate::render) bounds: [P2; 2],
}

pub(in crate::render) fn prepare(
    m: &Model,
    v: &Section,
    look: &Look,
    scale: f64,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<Prepared>> {
    let frame = Frame::of(v);
    let mut prepared = Vec::new();
    for (id, a) in drawings(m, look) {
        if cancelled() {
            return None;
        }
        let Some((chart, geometry)) = surface_geometry(m, id, a, scale) else { continue };
        let Geometry { strokes, hatch, fill } = &geometry;
        let mut points = strokes.iter().flat_map(|path| path.iter()).chain(hatch.iter().flatten()).chain(fill.iter().flatten()).peekable();
        if points.peek().is_some() {
            let bounds = bounds(points.map(|&p| frame.seen(p)));
            prepared.push(Prepared { id, chart, geometry, bounds });
        }
    }
    Some(prepared)
}

pub(crate) struct Cover {
    owner: Id,
    projected: Vec<P2>,
    on_screen: [P2; 2],
    edges: Vec<(P2, P2)>,
    plane: Depth,
}

/// Orthographic depth as an affine function of a point in the view's two axes.
struct Depth {
    origin: P2,
    at_origin: f64,
    gradient: P2,
}

impl Depth {
    fn of(frame: &Frame, [a, b, c]: [P3; 3]) -> Option<Self> {
        let origin = frame.seen(a);
        let (u, v) = (frame.seen(b) - origin, frame.seen(c) - origin);
        let det = u.cross(v);
        if det.abs() <= EDGE_EPSILON {
            return None;
        }
        let at_origin = frame.past(a);
        let (s, t) = (frame.past(b) - at_origin, frame.past(c) - at_origin);
        let gradient = P2((s * v.1 - t * u.1) / det, (u.0 * t - v.0 * s) / det);
        Some(Self { origin, at_origin, gradient })
    }

    fn at(&self, p: P2) -> f64 {
        self.at_origin + self.gradient.dot(p - self.origin)
    }
}

fn clipped_span(span: (f64, f64), at_start: f64, at_end: f64) -> Option<(f64, f64)> {
    let (a, b) = span;
    match (at_start >= 0.0, at_end >= 0.0) {
        (true, true) => Some(span),
        (false, false) => None,
        (true, false) => Some((a, b.min(at_start / (at_start - at_end)))),
        (false, true) => Some((a.max(at_start / (at_start - at_end)), b)),
    }
    .filter(|(a, b)| b - a > EDGE_EPSILON)
}

/// A stroke's edges share their projected vertices and usually overlap the same foreground solids.
struct Strokes<'a> {
    chart: &'a Chart,
    frame: &'a Frame,
    toward: P3,
    host: Option<Id>,
    far: Option<f64>,
    crop: Option<(f64, [f64; 2])>,
    covers: &'a [Cover],
    /// For a cylindrical face the normal points along the radius, with the wall's side choosing its sign.
    radial: Option<(P2, f64)>,
    flat_normal: Option<P3>,
    vertices: Vec<(P2, f64)>,
    candidates: Vec<usize>,
    hidden: Vec<(f64, f64)>,
}

impl<'a> Strokes<'a> {
    fn new(chart: &'a Chart, v: &Section, frame: &'a Frame, toward: P3, host: Option<Id>, covers: &'a [Cover]) -> Self {
        let radial = match &chart.surface {
            Surface::Side { axis, out, .. } => axis.arc().map(|(centre, _, _, sweep)| (centre, -sweep.signum() * *out)),
            Surface::Round { centre, .. } => Some((*centre, 1.0)),
            _ => None,
        };
        let flat_normal = match &chart.surface {
            Surface::Plane { normal, .. } => Some(*normal),
            Surface::Side { axis, .. } if axis.arc().is_none() => Some(chart.normal(P2::default())),
            _ => None,
        };
        Self {
            chart,
            frame,
            toward,
            host,
            far: v.depth,
            crop: v.crop.map(|heights| (v.start.dist(v.end), heights)),
            covers,
            radial,
            flat_normal,
            vertices: Vec::new(),
            candidates: Vec::new(),
            hidden: Vec::new(),
        }
    }

    fn normal(&self, midpoint: P3) -> P3 {
        if let Some(normal) = self.flat_normal {
            return normal;
        }
        if let Some((centre, outward)) = self.radial {
            // The midpoint of a chord can be inside the cylinder. Its plan direction from the centre
            // still gives the normal at the nearest point, without going through a station and back.
            let radial = P2(midpoint[0], midpoint[1]) - centre;
            let length = radial.dot(radial).sqrt();
            if length > EDGE_EPSILON && length.is_finite() {
                let n = radial * (outward / length);
                return [n.0, n.1, 0.0];
            }
        }
        self.chart.normal(self.chart.uv(midpoint))
    }

    fn path(&mut self, line: &[P3]) -> Vec<Vec<P2>> {
        let mut runs: Vec<Vec<P2>> = Vec::new();
        if line.len() < 2 {
            return runs;
        }
        self.vertices.clear();
        self.vertices.extend(line.iter().map(|&p| (self.frame.seen(p), self.frame.past(p))));
        let path_bounds = bounds(self.vertices.iter().map(|&(p, _)| p));
        self.candidates.clear();
        self.candidates.extend(self.covers.iter().enumerate().filter(|(_, c)| overlaps(path_bounds, c.on_screen)).map(|(i, _)| i));

        for (edge, projected) in line.windows(2).zip(self.vertices.windows(2)) {
            let [a, b] = [edge[0], edge[1]];
            let [(a2, ad), (b2, bd)] = [projected[0], projected[1]];
            let keep = || {
                let mut range = clipped_span((0.0, 1.0), ad, bd)?;
                if let Some(depth) = self.far {
                    range = clipped_span(range, depth - ad, depth - bd)?;
                }
                if let Some((len, [bottom, top])) = self.crop {
                    for (u, w) in [(a2.0, b2.0), (len - a2.0, len - b2.0), (a2.1 - bottom, b2.1 - bottom), (top - a2.1, top - b2.1)] {
                        range = clipped_span(range, u, w)?;
                    }
                }
                Some(range)
            };
            let Some((lo, hi)) = keep() else { continue };
            let mid = std::array::from_fn(|i| (a[i] + b[i]) * 0.5);
            let normal = self.normal(mid);
            if dot(normal, self.toward) <= 1e-6 {
                continue;
            }

            let span = bounds([a2, b2].into_iter());
            let (own_gap, foreign_gap) = (self.frame.occlusion_gap(normal, true), self.frame.occlusion_gap(normal, false));
            self.hidden.clear();
            self.hidden.extend(self.candidates.iter().filter_map(|&i| {
                let c = &self.covers[i];
                if !overlaps(span, c.on_screen) {
                    return None;
                }
                let tol = if Some(c.owner) == self.host { own_gap } else { foreign_gap };
                let (at_a, at_b) = (ad - c.plane.at(a2) - tol, bd - c.plane.at(b2) - tol);
                if at_a < 0.0 && at_b < 0.0 {
                    return None;
                }
                let span = inside(a2, b2, &c.edges, 0.0)?;
                clipped_span(span, at_a, at_b)
            }));
            self.hidden.sort_by(|a, b| a.0.total_cmp(&b.0));
            let at = |t| a2 + (b2 - a2) * t;
            let mut show = |start, stop| {
                let (start, stop) = (at(start), at(stop));
                if let Some(last) = runs.last_mut().filter(|r| r.last().is_some_and(|p| p.dist(start) < EDGE_EPSILON)) {
                    last.push(stop);
                } else {
                    runs.push(vec![start, stop]);
                }
            };
            let mut start = lo;
            for (a, b) in self.hidden.iter().copied().filter(|(a, b)| *a < hi && *b > lo) {
                if a - start > EDGE_EPSILON {
                    show(start, a);
                }
                start = start.max(b);
            }
            if hi - start > EDGE_EPSILON {
                show(start, hi);
            }
        }
        runs
    }
}

fn fill(tri: [P3; 3], chart: &Chart, v: &Section, frame: &Frame, host: Option<Id>, toward: P3, covers: &[Cover]) -> Vec<Vec<P2>> {
    let mid = std::array::from_fn(|i| (tri[0][i] + tri[1][i] + tri[2][i]) / 3.0);
    let normal = chart.normal(chart.uv(mid));
    if dot(normal, toward) <= 1e-6 {
        return Vec::new();
    }
    let Some(plane) = Depth::of(frame, tri) else { return Vec::new() };
    let surface = frame.kept(tri.to_vec(), v.depth, v.crop.map(|c| (v.start.dist(v.end), c)));
    let mut pieces: Vec<Vec<P2>> = vec![surface.into_iter().map(|p| frame.seen(p)).collect()];
    let span = bounds(pieces.iter().flatten().copied());
    for cover in covers.iter().filter(|c| overlaps(span, c.on_screen)) {
        let tol = frame.occlusion_gap(normal, Some(cover.owner) == host);
        let hole = geom::clip(&cover.projected, |p| plane.at(p) - cover.plane.at(p) - tol);
        if hole.len() >= 3 && geom::area(&hole).abs() > EDGE_EPSILON {
            pieces = pieces.into_iter().flat_map(|p| geom::subtract_convex(&p, &hole)).collect();
        }
    }
    pieces
        .into_iter()
        .filter_map(|mut ring| {
            let area = geom::area(&ring);
            if area.abs() < EDGE_EPSILON {
                return None;
            }
            if area < 0.0 {
                ring.reverse();
            }
            Some(ring)
        })
        .collect()
}

pub(crate) fn covers(frame: &Frame, solids: &[(Id, [P3; 3])]) -> Vec<Cover> {
    #[cfg(test)]
    if !solids.is_empty() {
        crate::survey_drawn_tests::SECTION_COVERS.with(|n| n.set(n.get() + 1));
    }
    solids
        .iter()
        .filter_map(|&(owner, tri)| {
            let plane = Depth::of(frame, tri)?;
            let space = frame.kept(tri.to_vec(), None, None);
            let seen: Vec<_> = space.iter().map(|p| frame.seen(*p)).collect();
            let area = geom::area(&seen);
            if area.abs() < EDGE_EPSILON {
                return None;
            }
            let edges = geom::ring_edges(&seen).map(|(a, b)| if area > 0.0 { (a, b) } else { (b, a) }).collect();
            Some(Cover { owner, on_screen: bounds(seen.iter().copied()), projected: seen, edges, plane })
        })
        .collect()
}

/// Clip the open centreline in face coordinates, then against the same crop, depth and
/// foreground geometry as other ink on a face. No minimum projected area applies to a stroke.
pub(crate) fn crack_lines(chart: &Chart, path: &[P2], v: &Section, host: Option<Id>, covers: &[Cover]) -> Vec<Vec<P2>> {
    let frame = Frame::of(v);
    let look = v.looking();
    let mut strokes = Strokes::new(chart, v, &frame, [-look.0, -look.1, 0.0], host, covers);
    let mut lines: Vec<Vec<P2>> = Vec::new();
    for edge in path.windows(2).flat_map(|w| crate::face_linework::clip_segment(chart, [w[0], w[1]])) {
        for run in strokes.path(&chart.lift_path(&edge, super::step(chart))) {
            if let Some(last) = lines.last_mut().filter(|l| l.last().is_some_and(|p| p.dist(run[0]) < EDGE_EPSILON)) {
                last.extend_from_slice(&run[1..]);
            } else {
                lines.push(run);
            }
        }
    }
    lines
}

pub(in crate::render) fn section(
    d: &mut Drawing,
    m: &Model,
    v: &Section,
    hiding: &crate::render::survey::Hiding,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<()> {
    if hiding.drawings.is_empty() {
        return Some(());
    }
    let frame = Frame::of(v);
    let looking = v.looking();
    let toward = [-looking.0, -looking.1, 0.0];
    let covers = &hiding.covers;
    for Prepared { id, chart, geometry: g, .. } in &hiding.drawings {
        if cancelled() {
            return None;
        }
        let Some(Element::FaceLinework(a)) = m.elements.get(*id) else { continue };
        let host = m.elements.id(a.host);
        let mut strokes = Strokes::new(chart, v, &frame, toward, host, covers);
        let lines = g.strokes.iter().flat_map(|line| strokes.path(line)).collect::<Vec<_>>();
        let hatch = g
            .hatch
            .iter()
            .flat_map(|line| strokes.path(line))
            .flat_map(|r| r.windows(2).map(|p| [p[0], p[1]]).collect::<Vec<_>>())
            .collect::<Vec<_>>();
        let fill = g.fill.iter().flat_map(|&tri| fill(tri, chart, v, &frame, host, toward, covers)).collect::<Vec<_>>();
        paint(d, m, *id, a, &lines, &hatch, &fill);
    }
    Some(())
}
