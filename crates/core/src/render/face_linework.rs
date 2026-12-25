//! Face-local curves and hatches shared by the drawings and the 3D scene.

mod batches;
mod decal;
pub(super) mod plan;
mod section;
#[cfg(test)]
mod tests;

pub(crate) use batches::Cache as BatchCache;
pub(crate) use decal::{decal, stroke_decals};
pub(crate) use section::{Cover, covers, crack_lines};
pub(super) use section::{Prepared, prepare, section};

use std::sync::Arc;

use super::{Drawing, Part, Rgb};
use crate::face::{Chart, Surface};
use crate::face_linework::{FaceLinework, FaceRect, clip_segment};
use crate::fills::{self, Target};
use crate::geom::{self, P2, Region};
use crate::model::{Id, Model};
use crate::view3d::{P3, cross, dot, sub};

const MAX_HATCH: usize = 8192;
const MAX_PATCH: usize = 131_072;
const MIN_AREA: f64 = 1e-6;

/// Symbolic ink for a crack. Its footprint is never a measured area or a physical opening.
/// Clip each open segment to the same face and voids as linework, including periodic seams.
pub(crate) fn crack_stroke(chart: &Chart, path: &[P2]) -> Vec<Vec<P2>> {
    let segments = path.windows(2).flat_map(|w| clip_segment(chart, [w[0], w[1]]));
    let triangles = segments.flat_map(|edge| decal::ribbon(&edge, 10.0));
    PatchClip::new(chart).triangles(triangles).triangles.into_iter().map(|t| t.to_vec()).collect()
}

#[derive(Default)]
pub(crate) struct Geometry {
    pub(crate) strokes: Vec<Arc<[P3]>>,
    pub(crate) hatch: Vec<[P3; 2]>,
    pub(crate) fill: Vec<[P3; 3]>,
}

/// The visible part of the drawing in its host's own coordinates, projected onto the true surface.
#[cfg(test)]
pub(crate) fn geometry(m: &Model, a: &FaceLinework, scale: f64) -> Geometry {
    a.developed(m).map_or_else(Geometry::default, |(chart, drawing)| geometry_on(m, &drawing, &chart, scale))
}

fn surface_geometry(m: &Model, id: Id, a: &FaceLinework, scale: f64) -> Option<(Chart, Geometry)> {
    let chart = m.face_chart(a.host, a.face)?;
    let k = chart.station_scale();
    let chart = chart.developed();
    let geometry = if let Some(batches) = m.derived.face_linework_batches.get(m.guid(id), a, &chart, k, None) {
        let mut geometry = Geometry::default();
        let mut room = MAX_PATCH;
        for path in batches.batches.iter().flat_map(batches::Batch::lifted) {
            if room < 2 {
                break;
            }
            let len = path.len().min(room);
            geometry.strokes.push(if len == path.len() { Arc::clone(path) } else { Arc::from(&path[..len]) });
            room -= len;
        }
        geometry
    } else {
        geometry_on(m, &a.at_scale(k), &chart, scale)
    };
    Some((chart, geometry))
}

fn geometry_on(m: &Model, a: &FaceLinework, chart: &Chart, scale: f64) -> Geometry {
    let mut g = Geometry::default();
    let mut left = MAX_PATCH;
    let step = step(chart);
    for path in strokes_on(a, chart).0 {
        if left < 2 {
            break;
        }
        let line = lift_path(chart, &path, step, left);
        left -= line.len();
        g.strokes.push(Arc::from(line));
    }
    if let Some((pattern, region)) = fill_region(m, a) {
        if pattern.is_solid() {
            let clip = PatchClip::new(chart);
            let uv = clip.region(&region);
            g.fill = lift_triangles(chart, uv.triangles, 0.0);
        } else {
            for seg in hatch(pattern, region, scale).unwrap_or_default().into_iter().flat_map(|seg| clip_segment(chart, seg)) {
                if left < 2 {
                    break;
                }
                let p = lift_path(chart, &seg, step, left);
                left -= p.len();
                g.hatch.extend(p.windows(2).map(|p| [p[0], p[1]]));
            }
        }
    }
    g
}

fn lift_path(chart: &Chart, path: &[P2], step: f64, max: usize) -> Vec<P3> {
    if chart.is_single_plane() {
        return chart.lift_path(&path[..path.len().min(max)], step);
    }
    let mut line = Vec::new();
    for seg in path.windows(2) {
        let points = chart.lift_path(seg, step);
        let skip = usize::from(!line.is_empty());
        line.extend(points.into_iter().skip(skip).take(max - line.len()));
        if line.len() >= max {
            break;
        }
    }
    line
}

/// A stroke crossing a round face's seam keeps its pattern phase, so the two ends of the chart act as one point.
fn strokes_on(a: &FaceLinework, chart: &Chart) -> (Vec<Vec<P2>>, bool) {
    let (paths, incomplete) = a.clipped_strokes(chart);
    let Some(period) = chart.period() else { return (paths, incomplete) };
    let mut joined: Vec<Vec<P2>> = Vec::new();
    let mut last_raw = None::<P2>;
    for path in paths {
        let Some(&first) = path.first() else { continue };
        let across = last_raw.is_some_and(|p| ((p.0 - first.0).abs() - period).abs() < 1e-6 && (p.1 - first.1).abs() < 1e-6);
        last_raw = path.last().copied();
        if across
            && let Some(last) = joined.last_mut()
            && let Some(&end) = last.last()
        {
            let shift = P2(((end.0 - first.0) / period).round() * period, 0.0);
            last.extend(path.into_iter().skip(1).map(|p| p + shift));
        } else {
            joined.push(path);
        }
    }
    (joined, incomplete)
}

pub(super) fn fill_region<'a>(m: &'a Model, a: &FaceLinework) -> Option<(&'a fills::FillPattern, Region)> {
    Some((m.fill_patterns.get(a.fill.as_ref()?)?, a.region()?))
}

pub(super) fn hatch(p: &fills::FillPattern, r: Region, scale: f64) -> Option<Vec<[P2; 2]>> {
    let [lo, hi] = bounds(r.outer.iter().copied());
    let rings: Vec<_> = std::iter::once(r.outer).chain(r.holes).collect();
    let k = if p.target == Target::Drafting { scale } else { 1.0 };
    fills::strokes(p, &rings, k, (lo, hi), MAX_HATCH)
}

/// Draw a developed patch with the named line style's ink and the pen of each stroke.
pub(super) fn paint(d: &mut Drawing, m: &Model, id: Id, a: &FaceLinework, strokes: &[Vec<P2>], hatch: &[[P2; 2]], fill: &[Vec<P2>]) {
    let Some(style) = m.line_styles.get(&a.style) else { return };
    let [r, g, b] = style.color;
    let color = Rgb(r, g, b);
    d.own(Some(id));
    d.part(Part::Projection);
    d.sub(None);
    if !fill.is_empty() {
        d.fill(fill, color);
    }
    // As with a filled region, the hatch is thin and the boundary takes the selected line style.
    for seg in hatch {
        d.line(seg, crate::pen::Pen::FINE, color, false);
    }
    for path in strokes {
        d.styled(m, style, path.iter().map(|p| d.view.px(*p)).collect(), false);
    }
    d.own(None);
}

pub(super) fn bounds(pts: impl Iterator<Item = P2>) -> [P2; 2] {
    pts.fold([P2(f64::INFINITY, f64::INFINITY), P2(f64::NEG_INFINITY, f64::NEG_INFINITY)], |[lo, hi], p| {
        [P2(lo.0.min(p.0), lo.1.min(p.1)), P2(hi.0.max(p.0), hi.1.max(p.1))]
    })
}

fn overlaps([lo, hi]: [P2; 2], [a, b]: [P2; 2]) -> bool {
    lo.0 <= b.0 && hi.0 >= a.0 && lo.1 <= b.1 && hi.1 >= a.1
}

fn step(chart: &Chart) -> f64 {
    match &chart.surface {
        Surface::Side { axis, .. } => axis.arc().map_or(f64::INFINITY, |(_, r, _, _)| (r * 0.04).min(100.0).max(axis.length() / 4095.0)),
        Surface::Round { radius, .. } => (radius * 0.04).min(100.0),
        _ => f64::INFINITY,
    }
}

fn within(ring: &[P2], convex: &[P2]) -> Vec<P2> {
    let sign = geom::area(convex).signum();
    let mut out = ring.to_vec();
    for (a, b) in geom::ring_edges(convex) {
        out = geom::clip(&out, |p| sign * (b - a).cross(p - a));
        if out.len() < 3 {
            break;
        }
    }
    out
}

pub(super) struct TriangleBudget {
    pub(super) triangles: Vec<[P2; 3]>,
    limit: usize,
    pub(super) incomplete: bool,
}

impl TriangleBudget {
    fn new(limit: usize) -> Self {
        Self { triangles: Vec::new(), limit, incomplete: false }
    }

    fn push(&mut self, triangle: [P2; 3]) -> bool {
        if self.triangles.len() == self.limit {
            self.incomplete = true;
            return false;
        }
        self.triangles.push(triangle);
        true
    }

    /// Whether this patch fit the aggregate budget. An incomplete patch does not prevent
    /// later patches from using any space that still remains.
    fn append(&mut self, patch: Self) -> bool {
        let room = self.limit - self.triangles.len();
        let fits = patch.triangles.len() <= room;
        self.incomplete |= patch.incomplete || !fits;
        self.triangles.extend(patch.triangles.into_iter().take(room));
        fits
    }
}

pub(super) struct PatchClip<'a> {
    chart: &'a Chart,
    rect: Option<FaceRect>,
    faces: Vec<([P2; 2], Vec<P2>)>,
    openings: Vec<([P2; 2], Vec<P2>)>,
    step: f64,
}

impl<'a> PatchClip<'a> {
    fn new(chart: &'a Chart) -> Self {
        let pieces =
            |rings: &[Vec<P2>]| rings.iter().flat_map(|r| crate::walls::convex_pieces(r)).map(|r| (bounds(r.iter().copied()), r)).collect();
        // On a faceted side the indexed facet polygons partition the chart themselves.
        let faces = if chart.facet_index.is_some() { Vec::new() } else { pieces(&chart.outline) };
        Self { chart, rect: FaceRect::new(chart), faces, openings: pieces(&chart.openings), step: step(chart) }
    }

    /// An unrolled view clips the same patch without subdividing it to follow the curvature in 3D.
    pub(super) fn unrolled(chart: &'a Chart) -> Self {
        Self { step: f64::INFINITY, ..Self::new(chart) }
    }

    pub(super) fn region(&self, r: &Region) -> TriangleBudget {
        let Ok(mesh) = crate::triangulation::constrained(&r.outer, &r.holes, &[], &[]) else {
            return TriangleBudget { incomplete: true, ..TriangleBudget::new(MAX_PATCH) };
        };
        self.triangles(mesh.triangles.into_iter().map(|t| t.map(|i| mesh.points[i])))
    }

    pub(super) fn triangles(&self, triangles: impl Iterator<Item = [P2; 3]>) -> TriangleBudget {
        self.triangles_with_limit(triangles, MAX_PATCH)
    }

    fn triangles_with_limit(&self, triangles: impl Iterator<Item = [P2; 3]>, limit: usize) -> TriangleBudget {
        let mut out = TriangleBudget::new(limit);
        for tri in triangles {
            if self.rect.is_some_and(|r| r.contains(&tri)) {
                if geom::area(&tri).abs() > MIN_AREA {
                    let fits = if self.chart.is_single_plane() { out.push(tri) } else { self.triangulate_piece(&tri, &mut out) };
                    if !fits {
                        return out;
                    }
                }
                continue;
            }
            let [lo, hi] = bounds(tri.into_iter());
            let turn = match self.chart.period() {
                Some(period) => ((lo.0 / period).floor() as i64, (hi.0 / period).floor() as i64),
                None => (0, 0),
            };
            if turn.1.saturating_sub(turn.0) > 64 {
                out.incomplete = true;
                continue;
            }
            for turn in turn.0..=turn.1 {
                let offset = self.chart.period().map_or(0.0, |p| p * turn as f64);
                let tri = tri.map(|p| P2(p.0 - offset, p.1));
                let span = bounds(tri.into_iter());
                let pieces = match (&self.chart.surface, &self.chart.facet_index) {
                    (Surface::FacetedSide { facets, .. }, Some(index)) => index
                        .overlapping_ring(&tri)
                        .into_iter()
                        .filter_map(|i| facets.get(i))
                        .map(|(r, _)| within(&tri, r))
                        .collect::<Vec<_>>(),
                    _ => self.faces.iter().filter(|(b, _)| overlaps(span, *b)).map(|(_, r)| within(&tri, r)).collect(),
                };
                for piece in pieces.into_iter().filter(|r| r.len() >= 3 && geom::area(r).abs() > MIN_AREA) {
                    let mut net = vec![piece];
                    for (_, hole) in self.openings.iter().filter(|(b, _)| overlaps(span, *b)) {
                        net = net.into_iter().flat_map(|r| geom::subtract_convex(&r, hole)).take(MAX_PATCH + 1).collect();
                        if net.is_empty() {
                            break;
                        }
                        if net.len() > MAX_PATCH {
                            out.incomplete = true;
                            return out;
                        }
                    }
                    for piece in net {
                        if !self.triangulate_piece(&piece, &mut out) {
                            return out;
                        }
                    }
                }
            }
        }
        out
    }

    fn triangulate_piece(&self, ring: &[P2], out: &mut TriangleBudget) -> bool {
        let step = self.step;
        let [lo, hi] = bounds(ring.iter().copied());
        let first = (lo.0 / step).floor();
        let n = (((hi.0 / step).ceil() - first) as usize).clamp(1, 4096);
        for i in 0..n {
            let clipped;
            let strip = if n == 1 {
                ring
            } else {
                let x = |k| (first + k as f64) * step;
                clipped = geom::clip(&geom::clip(ring, |p| p.0 - x(i)), |p| x(i + 1) - p.0);
                &clipped
            };
            let Some((&a, rest)) = strip.split_first() else { continue };
            for p in rest.windows(2) {
                if (p[0] - a).cross(p[1] - a).abs() > MIN_AREA && !out.push([a, p[0], p[1]]) {
                    return false;
                }
            }
        }
        true
    }
}

fn lift_triangles(chart: &Chart, uv: Vec<[P2; 3]>, lift: f64) -> Vec<[P3; 3]> {
    let mut projector = chart.projector();
    uv.into_iter()
        .filter_map(|tri| {
            let n = projector.normal((tri[0] + tri[1] + tri[2]) * (1.0 / 3.0));
            let [a, b, c] = tri.map(|q| {
                let (p, normal) = match &chart.surface {
                    Surface::FacetedSide { axis, out, .. } => {
                        // Keep adjacent facets' shared edge together when moving the marking off the surface.
                        let xy = axis.tangent(0.0).perp() * *out;
                        (projector.point(q), [xy.0, xy.1, 0.0])
                    }
                    _ => projector.point_and_normal(q),
                };
                std::array::from_fn(|i| p[i] + normal[i] * lift)
            });
            if [a, b, c].iter().flatten().any(|v| !v.is_finite()) {
                return None;
            }
            Some(if dot(cross(sub(b, a), sub(c, a)), n) >= 0.0 { [a, b, c] } else { [a, c, b] })
        })
        .collect()
}

#[cfg(test)]
mod budget_tests {
    use super::*;
    use crate::engine::Session;
    use serde_json::json;

    #[test]
    fn clipping_budget_distinguishes_exact_capacity_from_one_triangle_too_many() {
        for arc in [0, 30] {
            let mut s = Session::new();
            let host =
                s.execute("wall", &json!({"points": [[0, 0], [4000, 0]], "height": 3000, "arc": arc})).unwrap()["ids"][0].as_u64().unwrap();
            let chart = s.model.face_chart(s.model.guid(host), crate::face::FaceId::Exterior).unwrap().developed();
            let clip = PatchClip::new(&chart);
            let tri = [P2(20.0, 20.0), P2(30.0, 20.0), P2(20.0, 30.0)];
            let exact = clip.triangles_with_limit([tri, tri].into_iter(), 2);
            assert_eq!(exact.triangles.len(), 2);
            assert!(!exact.incomplete);
            let extra = clip.triangles_with_limit([tri, tri, tri].into_iter(), 2);
            assert_eq!(extra.triangles, exact.triangles);
            assert!(extra.incomplete);
        }
    }

    #[test]
    fn stroke_budget_keeps_exact_fits_and_reports_an_omitted_triangle_or_patch() {
        let tri = [P2(20.0, 20.0), P2(30.0, 20.0), P2(20.0, 30.0)];
        let mut all = TriangleBudget::new(1);
        let patch = || TriangleBudget { triangles: vec![tri], ..TriangleBudget::new(1) };
        assert!(all.append(patch()));
        assert!(all.append(TriangleBudget::new(1)));
        assert!(!all.incomplete);
        assert!(!all.append(patch()));
        assert_eq!(all.triangles, [tri]);
        assert!(all.incomplete);

        let mut all = TriangleBudget::new(2);
        assert!(all.append(TriangleBudget { incomplete: true, ..patch() }));
        assert!(all.append(patch()));
        assert_eq!(all.triangles, [tri, tri]);
        assert!(all.incomplete);
    }
}
