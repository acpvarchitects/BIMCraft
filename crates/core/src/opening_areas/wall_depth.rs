//! Map the cutter skin to distance along the wall and depth between its physical faces.

use super::P3;
use crate::geom::{self, P2};
use crate::model::{Model, Opening};
use crate::view3d::{cross, sub};
use crate::walls;

/// A plan triangle of a wall span, and the same three corners in the developed wall.
/// Its inner and outer edges keep their respective chord lengths. Adjacent spans agree
/// on their entire common cross-section, including where a rectangular jamb splits a facet.
struct Cell {
    plan: [P2; 3],
    developed: [P2; 3],
}

const BARY: [P2; 3] = [P2(0., 0.), P2(1., 0.), P2(0., 1.)];

fn interpolate(values: [f64; 3], p: P2) -> f64 {
    values[0] + (values[1] - values[0]) * p.0 + (values[2] - values[0]) * p.1
}

impl Cell {
    fn develop(&self, tri: &[P3; 3], out: &mut Vec<[P3; 3]>) {
        let [a, b, c] = self.plan;
        let determinant = (b - a).cross(c - a);
        if determinant <= 1e-9 {
            return;
        }
        let xy = tri.map(|p| P2(p[0], p[1]));
        let mut poly = BARY.to_vec();
        let normal = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
        for (p, q) in geom::ring_edges(&self.plan) {
            let dir = (q - p).unit();
            let side = xy.map(|v| {
                let d = dir.cross(v - p);
                if d.abs() < 1e-8 { 0.0 } else { d }
            });
            if side.iter().all(|d| *d < 0.0) {
                return;
            }
            // Each already-clipped prism has its own cap on a shared station. Keep
            // that cap in the cell on its occupied side instead of discarding it or
            // mapping it twice. The sign follows from the outward winding.
            if side.iter().all(|d| *d == 0.0) && dir.cross(P2(normal[0], normal[1])) >= 0.0 {
                return;
            }
            poly = geom::clip(&poly, |t| interpolate(side, t));
            if poly.len() < 3 {
                return;
            }
        }
        if geom::area(&poly).abs() < 1e-16 {
            return;
        }
        let [u, v, w] = self.developed;
        let mapped: Vec<_> = poly
            .iter()
            .map(|&t| {
                let p = xy[0] + (xy[1] - xy[0]) * t.0 + (xy[2] - xy[0]) * t.1;
                let d = u + (v - u) * ((p - a).cross(c - a) / determinant) + (w - u) * ((b - a).cross(p - a) / determinant);
                [d.0, d.1, interpolate(tri.map(|p| p[2]), t)]
            })
            .collect();
        for j in 2..mapped.len() {
            out.push([mapped[0], mapped[j - 1], mapped[j]]);
        }
    }
}

/// Restrict the cutters to the physical host before finding connected parts.
pub(super) fn clip_to_wall(
    cutters: Vec<Vec<[P3; 3]>>,
    m: &Model,
    opening: &Opening,
    meter: &mut crate::csg::Meter,
) -> Option<Vec<Vec<[P3; 3]>>> {
    use crate::view3d::dot;

    let id = m.elements.id(opening.host)?;
    let w = m.wall(id)?;
    let placement = m.opening_placement(opening)?;
    let unplace = |p: P3| {
        let v = sub(p, placement.origin);
        placement.axes.map(|axis| dot(v, axis))
    };
    let to_local = |p: P2| {
        let v = unplace([p.0, p.1, placement.origin[2]]);
        P2(v[0], v[1])
    };
    let first = walls::cap(m, id, false).into_iter().map(to_local).collect::<Vec<_>>();
    let last = walls::cap(m, id, true).into_iter().map(to_local).collect::<Vec<_>>();
    let (bottom, top) = (m.own_base(w) - placement.origin[2], m.own_top(w) - placement.origin[2]);
    let (outer, inner) = walls::faces(m, w);
    let half = (outer - inner) / 2.0;
    let middle = m.opening_origin(opening)[1];
    let within_end = |p: P2, end: &[P2]| end.windows(2).all(|s| (s[1] - s[0]).cross(p - s[0]) <= 1e-8);
    let interior = walls::Axis::of(w).arc().is_none()
        && w.attach_base.is_none()
        && w.attach_top.is_none()
        && cutters.iter().flatten().flatten().all(|p| {
            let plan = P2(p[0], p[1]);
            p[2] >= bottom && p[2] <= top && (p[1] - middle).abs() <= half && within_end(plan, &first) && within_end(plan, &last)
        });
    if interior {
        return Some(cutters);
    }

    let prisms = crate::view3d::wall_envelope(m, id);
    let cutter_bounds: Vec<_> = cutters.iter().map(|mesh| crate::csg::bounds(mesh)).collect();
    let mut result = Vec::new();
    for prism in prisms {
        meter.spend(prism.len() + cutters.len()).ok()?;
        let prism: Vec<_> = prism.into_iter().map(|tri| tri.map(unplace)).collect();
        let host_bounds = crate::csg::bounds(&prism);
        for (cutter, &bounds) in cutters.iter().zip(&cutter_bounds) {
            if crate::csg::boxes_miss(host_bounds, bounds) {
                continue;
            }
            let clipped = crate::csg::intersect(cutter, &prism, meter).ok()?;
            result.extend(super::passages::shells(clipped, Some(meter))?);
        }
    }
    Some(result)
}

/// Returns the limits used for the depth sweep. The common straight-wall case retains the
/// original, exact family coordinates as long as every cutter lies between the physical ends.
pub(super) fn prepare(meshes: &mut [Vec<[P3; 3]>], m: &Model, opening: &Opening, meter: &mut crate::csg::Meter) -> Option<(f64, f64)> {
    let id = m.elements.id(opening.host)?;
    let w = m.wall(id)?;
    let placement = m.opening_placement(opening)?;
    let local = |p: P2| {
        let v = P2(p.0 - placement.origin[0], p.1 - placement.origin[1]);
        P2(v.dot(P2(placement.axes[0][0], placement.axes[0][1])), v.dot(P2(placement.axes[1][0], placement.axes[1][1])))
    };
    let axis = walls::Axis::of(w);
    let (outer, inner) = walls::faces(m, w);
    let first = walls::cap(m, id, false);
    let last = walls::cap(m, id, true);
    if axis.arc().is_none() {
        let middle = m.opening_origin(opening)[1];
        let half = (outer - inner) / 2.0;
        return Some((middle - half, middle + half));
    }
    let (_, stations) = walls::prism_stations(m, id, w, true, true, None);
    let sides: Vec<_> = stations
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            let (inside, outside) = if i == 0 {
                (*first.first()?, *first.last()?)
            } else if i + 1 == stations.len() {
                (*last.last()?, *last.first()?)
            } else {
                (axis.at(s, inner), axis.at(s, outer))
            };
            Some([local(inside), local(outside)])
        })
        .collect::<Option<_>>()?;
    let mut cells = Vec::new();
    let (mut inner_length, mut outer_length) = (0., 0.);
    for ends in sides.windows(2) {
        let [a, c] = ends[0];
        let [b, d] = ends[1];
        let da = P2(inner_length, inner);
        let dc = P2(outer_length, outer);
        inner_length += a.dist(b);
        outer_length += c.dist(d);
        let db = P2(inner_length, inner);
        let dd = P2(outer_length, outer);
        cells.push(Cell { plan: [a, b, d], developed: [da, db, dd] });
        cells.push(Cell { plan: [a, d, c], developed: [da, dd, dc] });
    }
    for mesh in meshes {
        let source = std::mem::take(mesh);
        for cell in &cells {
            meter.spend(source.len()).ok()?;
            for tri in &source {
                cell.develop(tri, mesh);
            }
        }
    }
    Some((inner, outer))
}
