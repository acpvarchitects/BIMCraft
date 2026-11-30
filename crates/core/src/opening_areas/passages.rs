//! Identify clear passages before summing the sections of the cutters.

use super::*;
use crate::geom::{self, P2};
use crate::view3d::{cross, dot, sub};
use std::collections::HashMap;

type Mesh = Vec<[P3; 3]>;

/// A single extrusion can contain multiple islands. Neighbouring triangles of its closed
/// skin share an edge; meeting at one vertex alone does not open a passage.
pub(super) fn shells(mesh: Mesh) -> Vec<Mesh> {
    let mut edges: HashMap<_, Vec<usize>> = HashMap::new();
    for (i, tri) in mesh.iter().enumerate() {
        let keys = tri.map(|p| p.map(|v| (v * 1e7).round() as i64));
        for j in 0..3 {
            let (a, b) = (keys[j], keys[(j + 1) % 3]);
            if a != b {
                edges.entry((a.min(b), a.max(b))).or_default().push(i);
            }
        }
    }
    let mut adjacent = vec![Vec::new(); mesh.len()];
    for triangles in edges.values() {
        if let &[a, b] = triangles.as_slice() {
            adjacent[a].push(b);
            adjacent[b].push(a);
        }
    }
    let components = groups(&adjacent);
    if components.len() == 1 {
        return vec![mesh];
    }
    components
        .into_iter()
        .map(|mut group| {
            group.sort_unstable();
            group.into_iter().map(|i| mesh[i]).collect()
        })
        .collect()
}

fn groups(adjacent: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut seen = vec![false; adjacent.len()];
    let mut result = Vec::new();
    for first in 0..seen.len() {
        if seen[first] {
            continue;
        }
        let mut stack = vec![first];
        let mut group = Vec::new();
        seen[first] = true;
        while let Some(i) = stack.pop() {
            group.push(i);
            for &next in &adjacent[i] {
                if !seen[next] {
                    seen[next] = true;
                    stack.push(next);
                }
            }
        }
        result.push(group);
    }
    result
}

/// The boolean subtraction partitions the cutter union into solids with disjoint interiors.
/// Two pieces communicate across a common face with positive area within the wall. This
/// includes cutters whose ends meet exactly, even if the two faces have different triangulations.
fn shared_face(a: &[P3; 3], b: &[P3; 3], low: f64, high: f64) -> bool {
    let n = cross(sub(a[1], a[0]), sub(a[2], a[0]));
    let length = dot(n, n).sqrt();
    if length == 0.0
        || dot(n, cross(sub(b[1], b[0]), sub(b[2], b[0]))) >= 0.0
        || b.iter().any(|p| dot(n, sub(*p, a[0])).abs() > 1e-5 * length)
    {
        return false;
    }
    let k = if n[0].abs() >= n[1].abs().max(n[2].abs()) {
        0
    } else if n[1].abs() >= n[2].abs() {
        1
    } else {
        2
    };
    let project = |p: P3| P2(p[(k + 1) % 3], p[(k + 2) % 3]);
    let [a0, a1, a2] = a.map(project);
    let target = b.map(project);
    let winding = geom::area(&target).signum();
    let mut poly = vec![P2(0., 0.), P2(1., 0.), P2(0., 1.)];
    for (p, q) in geom::ring_edges(&target) {
        poly = geom::clip(&poly, |t| winding * (q - p).cross(a0 - p + (a1 - a0) * t.0 + (a2 - a0) * t.1));
        if poly.len() < 3 {
            return false;
        }
    }
    let depth = |p: P2| a[0][1] + (a[1][1] - a[0][1]) * p.0 + (a[2][1] - a[0][1]) * p.1;
    if poly.iter().all(|&p| depth(p) <= low + SAME_DEPTH) || poly.iter().all(|&p| depth(p) >= high - SAME_DEPTH) {
        return false;
    }
    geom::area(&poly).abs() * length > 1e-8
}

pub(super) fn clear_section(meshes: &[Mesh], low: f64, high: f64, meter: &mut crate::csg::Meter) -> Option<f64> {
    if meshes.len() <= 1 {
        return Some(minimum_section(meshes.iter(), low, high));
    }
    let mut adjacent = vec![Vec::new(); meshes.len()];
    let bounds: Vec<_> = meshes.iter().map(|mesh| crate::csg::bounds(mesh)).collect();
    for (i, a) in meshes.iter().enumerate() {
        meter.spend(i + a.len()).ok()?;
        for (j, b) in meshes[..i].iter().enumerate() {
            if crate::csg::boxes_miss(bounds[i], bounds[j]) {
                continue;
            }
            let mut joined = false;
            for ta in a {
                meter.spend(b.len()).ok()?;
                if b.iter().any(|tb| shared_face(ta, tb, low, high)) {
                    joined = true;
                    break;
                }
            }
            if joined {
                adjacent[i].push(j);
                adjacent[j].push(i);
            }
        }
    }
    let mut through = Vec::new();
    for group in groups(&adjacent) {
        let parts = group.iter().map(|&i| &meshes[i]);
        if minimum_section(parts.clone(), low, high) > 1e-6 {
            through.extend(parts);
        }
    }
    Some(minimum_section(through, low, high))
}
