//! Surface patterns on a component's visible, painted top faces in a Fine-detail floor plan.
use super::*;
use crate::component_geometry::paint_plan::Tops;
use crate::family::Piece;
use crate::model::Component;

pub(super) fn on_screen(view: View, pieces: &[Piece]) -> bool {
    let [a, b] = view.shown();
    pieces.iter().any(|p| bounds(&p.outline).is_some_and(|(lo, hi)| lo.0 <= b.0 && hi.0 >= a.0 && lo.1 <= b.1 && hi.1 >= a.1))
}

pub(super) fn draw(d: &mut Drawing, m: &Model, c: &Component, pieces: &[Piece], tops: &Tops, range: &PlanRange) {
    let pl = m.component_placement(c);
    let anchor = (P2(pl.origin[0], pl.origin[1]), pl.axes[0][1].atan2(pl.axes[0][0]).to_degrees());
    let world = |q: P2| match tops.placement {
        Some(pl) => {
            let w = pl.place([q.0, q.1, 0.0]);
            P2(w[0], w[1])
        }
        None => q,
    };
    let paint: Vec<_> = pieces.iter().map(|p| crate::paint::piece_paint(c, p)).collect();
    let whole = c.params.get(crate::paint::KEY).and_then(|p| p.get("all")).and_then(serde_json::Value::as_str);
    let [a, b] = d.view.shown();
    for (i, face) in tops.faces.iter().enumerate() {
        let z = face.z + tops.placement.map_or(0.0, |p| p.origin[2]);
        if face.pieces.is_empty() || z < range.depth - TOL || z > range.cut + TOL {
            continue;
        }
        let material = face.key.and_then(|k| paint[face.piece].get(k as usize)).and_then(Option::as_deref).or(whole);
        let Some(material) = material.and_then(|n| m.materials.get(n)) else { continue };
        let pattern = material.surface_pattern.as_ref().and_then(|n| m.fill_patterns.get(n));
        if let Some(pat) = pattern
            && pat.target == crate::fills::Target::Model
            && !pat.is_solid()
        {
            let closest = pat.lines.iter().map(|l| l.spacing).fold(f64::INFINITY, f64::min);
            if closest * d.view.scale < 1.0 {
                continue;
            }
            if let Some(strokes) = crate::component_geometry::top_strokes(m, tops, pat) {
                let part = std::mem::replace(&mut d.part, Part::Pattern);
                for &[p, q] in &strokes[i] {
                    let (p, q) = (world(p), world(q));
                    if p.0.min(q.0) <= b.0 && p.0.max(q.0) >= a.0 && p.1.min(q.1) <= b.1 && p.1.max(q.1) >= a.1 {
                        d.line(&[p, q], Pen::FINE, FAINT, false);
                    }
                }
                d.part = part;
                continue;
            }
        }
        if pattern.is_none() && material.surface == Pattern::None {
            continue;
        }
        let place = |rings: &[Vec<P2>]| rings.iter().map(|r| r.iter().copied().map(world).collect()).collect::<Vec<Vec<P2>>>();
        let polygons = place(&face.pieces);
        if let Some(pattern) = pattern {
            fill_pattern(d, pattern, &place(&face.rings), &polygons, FAINT, anchor);
        } else {
            for ring in polygons {
                surface(d, &ring, material.surface, FAINT, anchor);
            }
        }
    }
}
