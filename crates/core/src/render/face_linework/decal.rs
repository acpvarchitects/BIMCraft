//! The same face-local geometry drawn as a thin marking on the host in 3D.

use super::{PatchClip, fill_region, hatch, lift_triangles, strokes_on};
use crate::face_linework::FaceLinework;
use crate::geom::{self, P2, Region};
use crate::model::Model;
use crate::pen::Pen;
use crate::render::{Prim, Rgb};
use crate::view3d::P3;

// A small outward offset keeps the ink in front of the host's tessellation, on either side of a curved wall.
const OFFSET: f64 = 2.0;

pub(crate) fn decal(m: &Model, a: &FaceLinework) -> Option<(Rgb, Vec<[P3; 3]>)> {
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
    let mut uv = Vec::new();
    for path in strokes_on(a, &chart) {
        if let Some(pattern) = pattern {
            let Some(&first) = path.first() else { continue };
            // Evaluate in local coordinates so f32 fields in the pattern preserve mm even far along a face.
            let pts: Vec<_> = path.iter().map(|p| ((p.0 - first.0) as f32, (p.1 - first.1) as f32)).collect();
            let point = |(x, y): (f32, f32)| first + P2(f64::from(x), f64::from(y));
            for prim in pattern.draw(&pts, scale as f32, width as f32, color) {
                match prim {
                    Prim::Line { pts, width, .. } => {
                        let path: Vec<_> = pts.into_iter().map(point).collect();
                        uv.extend(clip.triangles(ribbon(&path, f64::from(width)).into_iter()));
                    }
                    Prim::Fill { rings, .. } => {
                        let rings: Vec<Vec<P2>> = rings.into_iter().map(|r| r.into_iter().map(point).collect()).collect();
                        for region in regions(&rings) {
                            uv.extend(clip.region(&region));
                        }
                    }
                    _ => {}
                }
                if uv.len() >= super::MAX_PATCH {
                    break;
                }
            }
        } else {
            uv.extend(clip.triangles(ribbon(&path, width).into_iter()));
        }
        if uv.len() >= super::MAX_PATCH {
            break;
        }
    }
    let mut tris = lift_triangles(&chart, uv, OFFSET + 0.1);
    if let Some((pattern, region)) = fill_region(m, a) {
        let fill = if pattern.is_solid() {
            clip.region(&region)
        } else {
            let fine = weights.mm(Pen::FINE, false) * scale;
            clip.triangles(hatch(pattern, region, scale).into_iter().flat_map(|seg| ribbon(&seg, fine)))
        };
        tris.extend(lift_triangles(&chart, fill, OFFSET));
    }
    (!tris.is_empty()).then_some((color, tris))
}

/// The two sides of a stroke are mitred at its vertices, limited at very sharp turns.
fn ribbon(path: &[P2], width: f64) -> Vec<[P2; 3]> {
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
