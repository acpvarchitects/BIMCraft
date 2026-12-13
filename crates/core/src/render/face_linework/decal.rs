//! The same face-local geometry drawn as a thin marking on the host in 3D.

use super::{PatchClip, TriangleBudget, fill_region, hatch, lift_triangles, strokes_on};
use crate::face_linework::FaceLinework;
use crate::geom::{self, P2, Region};
use crate::model::{Guid, Model};
use crate::pen::Pen;
use crate::render::{Prim, Rgb};
use crate::view3d::P3;

// A small outward offset keeps the ink in front of the host's tessellation, on either side of a curved wall.
pub(super) const OFFSET: f64 = 2.0;
// Subdividing ribbons on a curved face adds triangles to every stroke. Bound their
// total independently of the clipping budget for any one patch or the drawing's fill.
const MAX_STROKE_TRIANGLES: usize = 262_144;

/// Complete independent ribbons on the supported chart, in the drawing's stroke order.
/// If a centreline needs clipping or any drawing limit is hit, the regular decal path still
/// supplies the same bounded geometry and its usual warnings.
pub(crate) fn stroke_decals(m: &Model, drawing: Guid, a: &FaceLinework) -> Option<(Rgb, Vec<[P3; 3]>, bool)> {
    let style = m.line_styles.get(&a.style)?;
    if style.pattern.as_ref().is_some_and(|name| m.line_patterns.contains_key(name)) {
        return None;
    }
    let chart = m.face_chart(a.host, a.face)?;
    let k = chart.station_scale();
    let chart = chart.developed();
    let scale = m.units.default_scale();
    let width = m.line_weights().at(scale).mm(style.pen, false).max(0.1) * scale;
    let batches = m.derived.face_linework_batches.get(drawing, a, &chart, k, Some(width))?;
    let inks: Vec<_> = batches.batches.iter().map(|batch| batch.ink.as_ref()).collect::<Option<_>>()?;
    let len = inks.iter().map(|ink| ink.tris.len()).sum::<usize>();
    if len > MAX_STROKE_TRIANGLES {
        return None;
    }
    let mut strokes = Vec::with_capacity(len);
    for ink in inks {
        strokes.extend_from_slice(&ink.tris);
    }
    let [r, g, b] = style.color;
    Some((Rgb(r, g, b), strokes, false))
}

/// The decal and whether some of its geometry exceeded a drawing budget.
pub(crate) fn decal(m: &Model, a: &FaceLinework) -> Option<(Rgb, Vec<[P3; 3]>, bool)> {
    let (chart, drawing) = a.developed(m)?;
    let a = drawing.as_ref();
    let style = m.line_styles.get(&a.style)?;
    let [r, g, b] = style.color;
    let color = Rgb(r, g, b);
    let scale = m.units.default_scale();
    let weights = m.line_weights().at(scale);
    let clip = PatchClip::new(&chart);
    let width = weights.mm(style.pen, false).max(0.1) * scale;
    let pattern = style.pattern.as_ref().and_then(|name| m.line_patterns.get(name));
    let mut uv = TriangleBudget::new(MAX_STROKE_TRIANGLES);
    let (paths, clipped) = strokes_on(a, &chart);
    'strokes: for path in paths {
        if let Some(pattern) = pattern {
            let Some(&first) = path.first() else { continue };
            // Evaluate in local coordinates so f32 fields in the pattern preserve mm even far along a face.
            let pts: Vec<_> = path.iter().map(|p| ((p.0 - first.0) as f32, (p.1 - first.1) as f32)).collect();
            let point = |(x, y): (f32, f32)| first + P2(f64::from(x), f64::from(y));
            for prim in pattern.draw(&pts, scale as f32, width as f32, color) {
                match prim {
                    Prim::Line { pts, width, .. } => {
                        let path: Vec<_> = pts.into_iter().map(point).collect();
                        if !uv.append(clip.triangles(ribbon(&path, f64::from(width)).into_iter())) {
                            break 'strokes;
                        }
                    }
                    Prim::Fill { rings, .. } => {
                        let rings: Vec<Vec<P2>> = rings.into_iter().map(|r| r.into_iter().map(point).collect()).collect();
                        for region in regions(&rings) {
                            if !uv.append(clip.region(&region)) {
                                break 'strokes;
                            }
                        }
                    }
                    _ => {}
                }
            }
        } else if !uv.append(clip.triangles(ribbon(&path, width).into_iter())) {
            break;
        }
    }
    let mut incomplete = clipped || uv.incomplete;
    let mut tris = lift_triangles(&chart, uv.triangles, OFFSET + 0.1);
    if let Some((pattern, region)) = fill_region(m, a) {
        let fill = if pattern.is_solid() {
            clip.region(&region)
        } else {
            let fine = weights.mm(Pen::FINE, false) * scale;
            let Some(strokes) = hatch(pattern, region, scale) else { return Some((color, tris, true)) };
            clip.triangles(strokes.into_iter().flat_map(|seg| ribbon(&seg, fine)))
        };
        incomplete |= fill.incomplete;
        tris.extend(lift_triangles(&chart, fill.triangles, OFFSET));
    }
    (!tris.is_empty() || incomplete).then_some((color, tris, incomplete))
}

/// The two sides of a stroke are mitred at its vertices, limited at very sharp turns.
pub(super) fn ribbon(path: &[P2], width: f64) -> Vec<[P2; 3]> {
    let side = |i: usize, p: P2| {
        let before = i.checked_sub(1).and_then(|k| path.get(k)).map(|&q| (p - q).unit());
        let after = path.get(i + 1).map(|&q| (q - p).unit());
        let normal = match (before, after) {
            (Some(a), Some(b)) if a.dot(b) >= -0.5 => (a.perp() + b.perp()) * (1.0 / (1.0 + a.dot(b))),
            (Some(a), _) | (_, Some(a)) => a.perp(),
            _ => P2(0.0, 0.0),
        };
        let n = normal * (width * 0.5);
        [p + n, p - n]
    };
    let mut corners = path.iter().enumerate().map(|(i, &p)| side(i, p));
    let Some(mut left) = corners.next() else { return Vec::new() };
    let mut out = Vec::new();
    for right in corners {
        out.extend([[left[0], left[1], right[0]], [left[1], right[1], right[0]]]);
        left = right;
    }
    out
}

/// Glyph and dot outlines mark alternating filled and empty interiors by nesting depth.
fn regions(rings: &[Vec<P2>]) -> Vec<Region> {
    let parents: Vec<Option<usize>> = rings
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let p = *r.first()?;
            let area = geom::area(r).abs();
            rings
                .iter()
                .enumerate()
                .filter(|(k, q)| *k != i && geom::area(q).abs() > area && geom::contains(q, p))
                .min_by(|(_, a), (_, b)| geom::area(a).abs().total_cmp(&geom::area(b).abs()))
                .map(|(k, _)| k)
        })
        .collect();
    rings
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let depth = std::iter::successors(parents[i], |k| parents[*k]).count();
            depth.is_multiple_of(2).then(|| Region {
                outer: r.clone(),
                holes: parents.iter().zip(rings).filter(|(parent, _)| **parent == Some(i)).map(|(_, r)| r.clone()).collect(),
            })
        })
        .collect()
}
