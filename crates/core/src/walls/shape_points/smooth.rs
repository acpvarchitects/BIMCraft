//! A local Clough–Tocher interpolant over the constrained face triangulation.

use std::collections::{BTreeMap, BTreeSet};

use crate::geom::{self, P2};
use crate::model::TOL;
use crate::triangulation::Triangulation;

const FACET_BUDGET: f64 = 36_000.0;
const MAX_DIVISIONS: usize = 10;
/// Boundary tangents within about nine degrees of the same line give a weak estimate of the cross-slope.
const MIN_TANGENT_SPREAD: f64 = 0.15;

fn edge(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// The same chains as the constrained triangulation, including points it accepts within TOL of a line.
fn split_edges(points: &[P2], lines: &[(P2, P2)]) -> BTreeSet<(usize, usize)> {
    let mut fixed = BTreeSet::new();
    let corner = |p: P2| points.iter().position(|q| q.dist(p) <= TOL);
    for &(a, b) in lines {
        let (Some(a), Some(b)) = (corner(a), corner(b)) else { continue };
        let (p, q) = (points[a], points[b]);
        let mut between: Vec<_> = points
            .iter()
            .enumerate()
            .filter(|&(i, &v)| i != a && i != b && geom::dist_to_segment(v, p, q) <= TOL)
            .map(|(i, &v)| (geom::param_on_segment(v, p, q), i))
            .collect();
        between.sort_unstable_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        let mut last = a;
        for next in between.into_iter().map(|(_, i)| i).chain([b]) {
            fixed.insert(edge(last, next));
            last = next;
        }
    }
    fixed
}

fn root(parents: &mut [usize], mut i: usize) -> usize {
    while parents[i] != i {
        parents[i] = parents[parents[i]];
        i = parents[i];
    }
    i
}

#[derive(Default)]
struct Sector {
    mean: P2,
    weight: f64,
    tangents: Vec<(P2, f64)>,
}

impl Sector {
    fn gradient(&self) -> P2 {
        let mean = self.mean * (1.0 / self.weight.max(f64::MIN_POSITIVE));
        match self.tangents.as_slice() {
            [] => mean,
            &[(a, za), (b, zb), ..] => {
                let (b, zb) = if a.dot(b) < 0.0 { (b * -1.0, -zb) } else { (b, zb) };
                let bisector = a + b;
                let along = bisector.unit();
                let normal = along.perp();
                let spread = (a - b).dot(normal);
                let ratio = spread.abs() / MIN_TANGENT_SPREAD;
                // Fit the averaged tangential slope in the bisector direction. Near collinearity, use the
                // surrounding facets for the cross-slope, blending into the exact fit as the angle opens.
                // The split edge heights themselves are set independently and stay linear.
                let cross_slope = if ratio >= 1.0 {
                    (za - zb) / spread
                } else {
                    let prior = mean.dot(normal);
                    let scale = spread * (3.0 - 2.0 * ratio) / MIN_TANGENT_SPREAD.powi(2);
                    prior + scale * (za - zb - spread * prior)
                };
                along * ((za + zb) / bisector.length()) + normal * cross_slope
            }
            &[(a, slope)] => mean + a * (slope - mean.dot(a)),
        }
    }
}

/// Cubic Bernstein coefficients on the three subtriangles meeting at the centroid.
struct Patch {
    corner: [f64; 3],
    /// Per outer edge, the terms with two copies of the first and last corner respectively.
    outer: [[f64; 2]; 3],
    /// Per corner, the terms with two copies of that corner and two copies of the centroid respectively.
    radial: [[f64; 2]; 3],
    inside: [f64; 3],
    centre: f64,
}

impl Patch {
    fn new(points: [P2; 3], z: [f64; 3], gradients: [P2; 3], fixed: [bool; 3], facet: P2) -> Self {
        let centre = points[0] + ((points[1] - points[0]) + (points[2] - points[0])) * (1.0 / 3.0);
        let outer = std::array::from_fn(|i| {
            let j = (i + 1) % 3;
            let edge = points[j] - points[i];
            let along = if fixed[i] { [z[j] - z[i]; 2] } else { [gradients[i].dot(edge), gradients[j].dot(edge)] };
            [z[i] + along[0] / 3.0, z[j] - along[1] / 3.0]
        });
        let near_corner: [f64; 3] = std::array::from_fn(|i| z[i] + gradients[i].dot(centre - points[i]) / 3.0);
        let inside = std::array::from_fn(|i| {
            let j = (i + 1) % 3;
            let [u, v] = outer[i];
            let mid = (z[i] + z[j] + 3.0 * (u + v)) / 8.0;
            let slope = 0.75 * (z[j] - z[i] + v - u);
            let edge = points[j] - points[i];
            let normal = edge.unit().perp();
            let delta = (centre - points[i]) - edge * 0.5;
            // Along an ordinary edge, both patches use the same midpoint normal derivative.
            let gradient = if fixed[i] { facet } else { (gradients[i] + gradients[j]) * 0.5 };
            let derivative = slope * delta.dot(edge) / edge.dot(edge) + gradient.dot(normal) * delta.dot(normal);
            2.0 * (mid + derivative / 3.0) - 0.5 * (near_corner[i] + near_corner[j])
        });
        // Across each radial edge the two opposite vertices sum to three centroids minus the shared corner.
        // Matching the adjacent Bernstein rows gives the remaining four coefficients.
        let radial = std::array::from_fn(|i| [near_corner[i], (near_corner[i] + inside[i] + inside[(i + 2) % 3]) / 3.0]);
        let centre = radial.iter().map(|r| r[1]).sum::<f64>() / 3.0;
        Self { corner: z, outer, radial, inside, centre }
    }

    fn at(&self, weights: [f64; 3]) -> f64 {
        let k = (0..3).min_by(|&i, &j| weights[i].total_cmp(&weights[j])).unwrap_or(0);
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        let (a, b, c) = (weights[i] - weights[k], weights[j] - weights[k], 3.0 * weights[k]);
        self.corner[i] * a * a * a
            + self.corner[j] * b * b * b
            + self.centre * c * c * c
            + 3.0
                * (self.outer[i][0] * a * a * b
                    + self.outer[i][1] * a * b * b
                    + self.radial[i][0] * a * a * c
                    + self.radial[j][0] * b * b * c
                    + self.radial[i][1] * a * c * c
                    + self.radial[j][1] * b * c * c)
            + 6.0 * self.inside[i] * a * b * c
    }
}

/// Refine each triangle on the same barycentric grid, interning the shared edge samples once.
/// The subdivision budget reduces density on large inputs and always keeps interior and edge samples.
pub(super) fn refine(mesh: &mut Triangulation, heights: &mut Vec<f64>, lines: &[(P2, P2)]) {
    let triangles = &mesh.triangles;
    let mut planes = Vec::with_capacity(triangles.len());
    let mut edges = BTreeMap::<_, Vec<_>>::new();
    for (t, &[a, b, c]) in triangles.iter().enumerate() {
        let (u, v) = (mesh.points[b] - mesh.points[a], mesh.points[c] - mesh.points[a]);
        let (du, dv) = (heights[b] - heights[a], heights[c] - heights[a]);
        planes.push((u.perp() * dv - v.perp() * du) * (1.0 / u.cross(v)));
        for (k, (a, b)) in [(a, b), (b, c), (c, a)].into_iter().enumerate() {
            edges.entry(edge(a, b)).or_default().push((t, k));
        }
    }
    if let Some((first, gradient)) = triangles.first().zip(planes.first()) {
        let a = first[0];
        let range = heights.iter().map(|z| z.abs()).fold(1.0, f64::max);
        if mesh
            .points
            .iter()
            .zip(heights.iter())
            .all(|(&p, &z)| (z - heights[a] - gradient.dot(p - mesh.points[a])).abs() <= 16.0 * f64::EPSILON * range)
        {
            return;
        }
    }
    let mut fixed = split_edges(&mesh.points, lines);
    fixed.extend(edges.iter().filter(|(_, incidences)| incidences.len() == 1).map(|(&edge, _)| edge));
    // Around each control point, a split separates the incident triangles into independent gradient sectors.
    let mut parents: Vec<_> = (0..triangles.len() * 3).collect();
    for (&side, incidences) in &edges {
        if fixed.contains(&side) {
            continue;
        }
        if let &[(t, i), (s, j)] = incidences.as_slice() {
            for (a, b) in [(i, (j + 1) % 3), ((i + 1) % 3, j)] {
                let a = root(&mut parents, t * 3 + a);
                let b = root(&mut parents, s * 3 + b);
                parents[a.max(b)] = a.min(b);
            }
        }
    }
    let sectors: Vec<_> = (0..parents.len()).map(|i| root(&mut parents, i)).collect();
    let mut estimates: Vec<_> = sectors.iter().map(|_| Sector::default()).collect();
    for (t, triangle) in triangles.iter().enumerate() {
        for i in 0..3 {
            let [a, b, c] = [triangle[i], triangle[(i + 1) % 3], triangle[(i + 2) % 3]];
            let (u, v) = (mesh.points[b] - mesh.points[a], mesh.points[c] - mesh.points[a]);
            let weight = u.cross(v).abs() / (u.dot(u) + v.dot(v));
            let sector = &mut estimates[sectors[t * 3 + i]];
            sector.mean = sector.mean + planes[t] * weight;
            sector.weight += weight;
            for (other, delta) in [(b, u), (c, v)] {
                if fixed.contains(&edge(a, other)) {
                    sector.tangents.push((delta.unit(), (heights[other] - heights[a]) / delta.length()));
                }
            }
        }
    }
    let (low, high) = heights.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &z| (lo.min(z), hi.max(z)));
    let mut gradients: Vec<_> = estimates.iter().map(Sector::gradient).collect();
    for (corners, triangle) in sectors.as_chunks::<3>().0.iter().zip(triangles) {
        for (&sector, &point) in corners.iter().zip(triangle) {
            if estimates[sector].tangents.is_empty() && (heights[point] == low || heights[point] == high) {
                gradients[sector] = P2::default();
            }
        }
    }
    let divisions = ((FACET_BUDGET / triangles.len().max(1) as f64).sqrt() as usize).clamp(3, MAX_DIVISIONS);
    let mut refined = Vec::with_capacity(triangles.len() * divisions * divisions);
    let mut edge_samples = BTreeMap::<_, Vec<_>>::new();
    let mut offset = vec![0; divisions + 1];
    for row in 1..=divisions {
        offset[row] = offset[row - 1] + divisions + 2 - row;
    }
    for (t, &triangle) in triangles.iter().enumerate() {
        let points = triangle.map(|i| mesh.points[i]);
        let z = triangle.map(|i| heights[i]);
        let grad = std::array::from_fn(|i| gradients[sectors[t * 3 + i]]);
        let is_fixed = std::array::from_fn(|i| fixed.contains(&edge(triangle[i], triangle[(i + 1) % 3])));
        let patch = Patch::new(points, z, grad, is_fixed, planes[t]);
        let mut lattice = Vec::with_capacity((divisions + 1) * (divisions + 2) / 2);
        let step = 1.0 / divisions as f64;
        for i in 0..=divisions {
            for j in 0..=divisions - i {
                let weights = [divisions - i - j, i, j];
                let id = if let Some(k) = weights.iter().position(|&n| n == divisions) {
                    triangle[k]
                } else if let Some(k) = weights.iter().position(|&n| n == 0) {
                    let (u, v) = ((k + 1) % 3, (k + 2) % 3);
                    let (a, b) = if triangle[u] < triangle[v] { (u, v) } else { (v, u) };
                    let samples = edge_samples.entry((triangle[a], triangle[b])).or_insert_with(|| {
                        (1..divisions)
                            .map(|n| {
                                let t = n as f64 * step;
                                let id = mesh.points.len();
                                mesh.points.push(points[a] + (points[b] - points[a]) * t);
                                let z = if is_fixed[u] {
                                    z[a] + (z[b] - z[a]) * t
                                } else {
                                    let mut at = [0.0; 3];
                                    (at[a], at[b]) = (1.0 - t, t);
                                    patch.at(at)
                                };
                                heights.push(z.clamp(low, high));
                                id
                            })
                            .collect()
                    });
                    samples[weights[b] - 1]
                } else {
                    let at = weights.map(|n| n as f64 * step);
                    let id = mesh.points.len();
                    mesh.points.push(points[0] + (points[1] - points[0]) * at[1] + (points[2] - points[0]) * at[2]);
                    heights.push(patch.at(at).clamp(low, high));
                    id
                };
                lattice.push(id);
            }
        }
        let id = |i: usize, j: usize| lattice[offset[i] + j];
        for i in 0..divisions {
            for j in 0..divisions - i {
                refined.push([id(i, j), id(i + 1, j), id(i, j + 1)]);
                if i + j + 1 < divisions {
                    refined.push([id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)]);
                }
            }
        }
    }
    mesh.triangles = refined;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sector_fit_uses_both_tangents_regardless_of_order() {
        let fit = |a, b| Sector { mean: P2(0.01, 0.04), weight: 1.0, tangents: vec![a, b] }.gradient();
        let near_straight = [(P2(1.0, 0.0), -0.032), (P2(-1.0, 0.0004).unit(), -0.032)];
        let [a, b] = near_straight;
        let gradient = fit(a, b);
        assert!(gradient.dist(fit(b, a)) < 1e-12);
        assert!((gradient.1 - 0.04).abs() < 0.004);

        let expected = P2(0.12, -0.07);
        for angle in [50.0_f64, 90.0, 115.0, 165.0] {
            let (y, x) = angle.to_radians().sin_cos();
            let (a, b) = (P2(1.0, 0.0), P2(x, y));
            let (a, b) = ((a, expected.dot(a)), (b, expected.dot(b)));
            assert!(fit(a, b).dist(expected) < 1e-12);
            assert!(fit(b, a).dist(expected) < 1e-12);
        }
    }

    #[test]
    fn cubic_patches_agree_in_value_and_derivative_across_a_shared_edge() {
        let gradients = [P2(2.0, -0.5), P2(-1.0, 0.3), P2(0.0, 0.0)];
        let left = Patch::new([P2(0.0, 0.0), P2(2.0, 0.0), P2(0.4, 1.0)], [3.0, 11.0, 7.0], gradients, [false; 3], P2::default());
        let right = Patch::new(
            [P2(2.0, 0.0), P2(0.0, 0.0), P2(1.7, -2.0)],
            [11.0, 3.0, 8.0],
            [gradients[1], gradients[0], P2(1.0, -1.0)],
            [false; 3],
            P2::default(),
        );
        for t in [0.2, 0.27, 0.5, 0.78] {
            let edge = left.at([1.0 - t, t, 0.0]);
            assert!((edge - right.at([t, 1.0 - t, 0.0])).abs() < 1e-12);
            let h = 1e-6;
            let up = left.at([1.0 - t - h * 0.8, t - h * 0.2, h]);
            let down = right.at([t - h * 0.425, 1.0 - t - h * 0.075, h * 0.5]);
            assert!(((up - edge) / h - (edge - down) / h).abs() < 3e-5);
        }
    }
}
