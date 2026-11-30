//! Express the cutter's depth relative to the two faceted faces of the curved wall.

use super::*;
use crate::geom::{self, P2};
use crate::hosting::Placement;
use crate::walls;

/// Between two radial stations the two wall faces are parallel chords. Wall depth is affine
/// on this strip, and agrees with the neighbouring strip on their common radial line.
/// Keep X and Z in the family's axes: the reported area is the projected clear opening.
pub(super) fn in_wall_depths(
    meshes: &mut [Vec<[P3; 3]>],
    axis: walls::Axis,
    (outer, inner): (f64, f64),
    placement: Placement,
    meter: &mut crate::csg::Meter,
) -> Option<()> {
    let local = |p: P2| {
        let v = P2(p.0 - placement.origin[0], p.1 - placement.origin[1]);
        P2(v.dot(P2(placement.axes[0][0], placement.axes[0][1])), v.dot(P2(placement.axes[1][0], placement.axes[1][1])))
    };
    let inner_face = axis.points(0.0, axis.length(), inner);
    let outer_face = axis.points(0.0, axis.length(), outer);
    for mesh in meshes {
        let source = std::mem::take(mesh);
        let Some(first) = source.first() else {
            continue;
        };
        let cap_z = first[0][2];
        for (i, (inside, outside)) in inner_face.windows(2).zip(outer_face.windows(2)).enumerate() {
            let (a, b) = (local(inside[0]), local(inside[1]));
            let (c, d) = (local(outside[0]), local(outside[1]));
            let n = (b - a).unit().perp();
            let span = (c - a).dot(n);
            if span <= 0.0 {
                return None;
            }
            meter.spend(source.len()).ok()?;
            for tri in &source {
                let plan = tri.map(|p| P2(p[0], p[1]));
                let left = plan.map(|p| (p - a).cross(c - a));
                let right = plan.map(|p| (d - b).cross(p - b));
                if left.iter().all(|v| *v < 0.0) || right.iter().all(|v| *v < 0.0) || (i != 0 && left.iter().all(|v| v.abs() < 1e-7)) {
                    continue;
                }
                // Clip in barycentric coordinates: this also works for vertical sides whose XY projection is a line.
                let interpolate = |values: [f64; 3], q: P2| values[0] + (values[1] - values[0]) * q.0 + (values[2] - values[0]) * q.1;
                let unit = [P2(0., 0.), P2(1., 0.), P2(0., 1.)];
                let poly = geom::clip(&unit, |p| interpolate(left, p));
                let poly = geom::clip(&poly, |p| interpolate(right, p));
                let at = |q| {
                    let xy = P2(interpolate(tri.map(|p| p[0]), q), interpolate(tri.map(|p| p[1]), q));
                    [xy.0, inner + (outer - inner) * (xy - a).dot(n) / span, interpolate(tri.map(|p| p[2]), q)]
                };
                if poly.len() < 3 {
                    continue;
                }
                let triangle_area = geom::area(&poly).abs();
                if triangle_area == 0.0 {
                    continue;
                }
                let mapped: Vec<_> = poly.iter().copied().map(at).collect();
                for j in 2..mapped.len() {
                    mesh.push([mapped[0], mapped[j - 1], mapped[j]]);
                }
                // At an actual wall end the adjacent strip is absent. Close that boundary for the
                // signed section integral; interior edges of these oriented fans cancel in pairs.
                for (end, edge, anchor) in [(i == 0, left, a), (i + 2 == inner_face.len(), right, b)] {
                    if !end {
                        continue;
                    }
                    let anchor = [anchor.0, inner, cap_z];
                    for j in 0..poly.len() {
                        let next = (j + 1) % poly.len();
                        if interpolate(edge, poly[j]).abs() < 1e-7 && interpolate(edge, poly[next]).abs() < 1e-7 {
                            mesh.push([mapped[next], mapped[j], anchor]);
                        }
                    }
                }
            }
        }
    }
    Some(())
}
