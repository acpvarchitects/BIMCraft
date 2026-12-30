use super::frame::{EPS, norm, unit};
use super::spline::{self, SPLINE_STEPS};
use super::{Curve, Frame};
use crate::family::Piece;
use crate::geom::{self, P2};
use crate::view3d::{P3, add, cross, dot, mul, sub};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// BIMCraft's native geometry is polygonal. Face references address triangles, not analytic B-rep surfaces.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub vertices: Vec<P3>,
    pub faces: Vec<[usize; 3]>,
    pub closed: bool,
}
impl Mesh {
    pub fn triangles(&self) -> Vec<[P3; 3]> {
        self.faces.iter().map(|f| f.map(|i| self.vertices[i])).collect()
    }
    /// The edges a drawing shows: where two faces meet folding more than `angle` degrees, and where only one face has the edge
    /// (an open border); not the diagonals that split a flat face into triangles.
    pub fn folds(&self, angle: f64) -> Vec<(P3, P3)> {
        let normal = |f: &[usize; 3]| {
            let [a, b, c] = f.map(|i| self.vertices[i]);
            let n = crate::view3d::cross(crate::view3d::sub(b, a), crate::view3d::sub(c, a));
            let l = crate::view3d::dot(n, n).sqrt();
            if l > 0. { crate::view3d::mul(n, 1. / l) } else { n }
        };
        let mut by_edge: std::collections::BTreeMap<(usize, usize), Vec<P3>> = std::collections::BTreeMap::new();
        for f in &self.faces {
            let n = normal(f);
            for k in 0..3 {
                let (a, b) = (f[k], f[(k + 1) % 3]);
                by_edge.entry((a.min(b), a.max(b))).or_default().push(n);
            }
        }
        let fold = angle.to_radians().cos();
        by_edge
            .into_iter()
            .filter(|(_, ns)| ns.len() != 2 || crate::view3d::dot(ns[0], ns[1]) < fold)
            .map(|((a, b), _)| (self.vertices[a], self.vertices[b]))
            .collect()
    }
    pub fn topology(&self) -> String {
        let mut hash = 0xcbf29ce484222325u64;
        for n in [self.vertices.len(), self.faces.len()].into_iter().chain(self.faces.iter().flatten().copied()) {
            for byte in (n as u64).to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
        format!("mesh-{hash:016x}")
    }
    pub fn edges(&self) -> Vec<[usize; 2]> {
        self.faces
            .iter()
            .flat_map(|[a, b, c]| [(*a, *b), (*b, *c), (*c, *a)])
            .map(|(a, b)| if a < b { (a, b) } else { (b, a) })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|(a, b)| [a, b])
            .collect()
    }
    pub fn signed_volume(&self) -> f64 {
        let o = self.vertices.first().copied().unwrap_or([0.; 3]);
        self.faces
            .iter()
            .map(|[a, b, c]| dot(sub(self.vertices[*a], o), cross(sub(self.vertices[*b], o), sub(self.vertices[*c], o))) / 6.)
            .sum()
    }
    pub fn area(&self) -> f64 {
        self.triangles().iter().map(|[a, b, c]| norm(cross(sub(*b, *a), sub(*c, *a))) * 0.5).sum()
    }
    pub fn piece(&self, material: String) -> Piece {
        let (bottom, top) = self.vertices.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[2]), hi.max(p[2])));
        let tris = self.triangles();
        Piece {
            faces: vec![0; tris.len()],
            keys: vec![crate::family::FormFace::All],
            tris,
            caps: self.faces.len(),
            outline: geom::hull(self.vertices.iter().map(|p| P2(p[0], p[1])).collect()),
            holes: Vec::new(),
            bottom: if bottom.is_finite() { bottom } else { 0. },
            top: if top.is_finite() { top } else { 0. },
            material,
            round: false,
            vis: None,
            nested: Vec::new(),
            paint: Vec::new(),
            form: crate::ids::Guid::default(),
            path: Vec::new(),
        }
    }
    pub fn face_frame(&self, index: usize, barycentric: P3) -> Result<Frame, String> {
        if barycentric.iter().any(|v| !v.is_finite() || *v < 0. || *v > 1.) || (barycentric.iter().sum::<f64>() - 1.).abs() > 1e-7 {
            return Err("Face barycentric coordinates must be nonnegative and sum to 1".into());
        }
        let indices = self.faces.get(index).ok_or_else(|| format!("Mesh face {index} does not exist"))?;
        let [a, b, c] = indices.map(|i| self.vertices[i]);
        Frame::from_z(
            add(add(mul(a, barycentric[0]), mul(b, barycentric[1])), mul(c, barycentric[2])),
            cross(sub(b, a), sub(c, a)),
            sub(b, a),
        )
    }
    pub fn edge_frame(&self, index: usize, t: f64) -> Result<Frame, String> {
        if !(0. ..=1.).contains(&t) {
            return Err("Edge parameter must be between 0 and 1".into());
        }
        let [a, b] = *self.edges().get(index).ok_or_else(|| format!("Mesh edge {index} does not exist"))?;
        let normal = self
            .faces
            .iter()
            .filter(|f| f.contains(&a) && f.contains(&b))
            .map(|f| cross(sub(self.vertices[f[1]], self.vertices[f[0]]), sub(self.vertices[f[2]], self.vertices[f[0]])))
            .fold([0.; 3], add);
        let origin = add(mul(self.vertices[a], 1. - t), mul(self.vertices[b], t));
        Frame::from_tangent(origin, sub(self.vertices[b], self.vertices[a]), normal).map(|(f, _)| f)
    }
    pub fn vertex_frame(&self, index: usize) -> Result<Frame, String> {
        let p = *self.vertices.get(index).ok_or_else(|| format!("Mesh vertex {index} does not exist"))?;
        let normal = self
            .faces
            .iter()
            .filter(|f| f.contains(&index))
            .map(|f| cross(sub(self.vertices[f[1]], self.vertices[f[0]]), sub(self.vertices[f[2]], self.vertices[f[0]])))
            .fold([0.; 3], add);
        Frame::from_z(p, normal, [1., 0., 0.])
    }
    pub(super) fn checked(mut self) -> Result<Self, String> {
        if self.vertices.len() > MAX_VERTICES || self.faces.len() > MAX_FACES {
            return Err(BUDGET.into());
        }
        if self.vertices.iter().flatten().any(|v| !v.is_finite() || v.abs() > 1e9) {
            return Err("Form has unusable coordinates".into());
        }
        for f in &self.faces {
            if f.iter().any(|i| *i >= self.vertices.len())
                || norm(cross(sub(self.vertices[f[1]], self.vertices[f[0]]), sub(self.vertices[f[2]], self.vertices[f[0]]))) < EPS
            {
                return Err("Form has a degenerate triangle".into());
            }
        }
        if self.closed {
            if self.signed_volume().abs() < EPS {
                return Err("Closed form has zero volume".into());
            }
            if self.signed_volume() < 0. {
                for f in &mut self.faces {
                    f.swap(1, 2);
                }
            }
            let mut uses = std::collections::BTreeMap::new();
            for [a, b, c] in &self.faces {
                for (a, b) in [(*a, *b), (*b, *c), (*c, *a)] {
                    let key = if a < b { (a, b) } else { (b, a) };
                    let entry = uses.entry(key).or_insert((0, 0));
                    entry.0 += 1;
                    entry.1 += if a < b { 1 } else { -1 };
                }
            }
            if uses.values().any(|(count, direction)| *count != 2 || *direction != 0) {
                return Err("Closed form is not a two-manifold mesh".into());
            }
        }
        Ok(self)
    }
}
/// Smallest-eigenvalue normal of the sampled profile's covariance, without flattening the original points.
pub fn profile_normal(points: &[P3]) -> Result<P3, String> {
    if points.len() < 3 {
        return Err("A profile needs at least three points".into());
    }
    let center = mul(points.iter().copied().fold([0.; 3], add), 1. / points.len() as f64);
    let mut matrix = [[0.; 3]; 3];
    let mut vectors = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for p in points {
        let d = sub(*p, center);
        for i in 0..3 {
            for j in 0..3 {
                matrix[i][j] += d[i] * d[j];
            }
        }
    }
    for _ in 0..32 {
        let (mut a, mut b) = (0, 1);
        for i in 0..3 {
            for j in i + 1..3 {
                if matrix[i][j].abs() > matrix[a][b].abs() {
                    (a, b) = (i, j);
                }
            }
        }
        if matrix[a][b].abs() < 1e-12 {
            break;
        }
        let angle = 0.5 * (2. * matrix[a][b]).atan2(matrix[b][b] - matrix[a][a]);
        let (s, c) = angle.sin_cos();
        let (aa, bb, ab) = (matrix[a][a], matrix[b][b], matrix[a][b]);
        matrix[a][a] = c * c * aa - 2. * s * c * ab + s * s * bb;
        matrix[b][b] = s * s * aa + 2. * s * c * ab + c * c * bb;
        matrix[a][b] = 0.;
        matrix[b][a] = 0.;
        for i in 0..3 {
            if i != a && i != b {
                let (x, y) = (matrix[i][a], matrix[i][b]);
                matrix[i][a] = c * x - s * y;
                matrix[a][i] = matrix[i][a];
                matrix[i][b] = s * x + c * y;
                matrix[b][i] = matrix[i][b];
            }
            let (x, y) = (vectors[i][a], vectors[i][b]);
            vectors[i][a] = c * x - s * y;
            vectors[i][b] = s * x + c * y;
        }
    }
    let mut index = 0;
    for i in 1..3 {
        if matrix[i][i] < matrix[index][index] {
            index = i;
        }
    }
    let mut normal = unit([vectors[0][index], vectors[1][index], vectors[2][index]])?;
    let sign = if normal[2].abs() > EPS {
        normal[2]
    } else if normal[1].abs() > EPS {
        normal[1]
    } else {
        normal[0]
    };
    if sign < 0. {
        normal = mul(normal, -1.);
    }
    Ok(normal)
}
pub(super) fn cap(points: &[P3]) -> Result<Vec<[usize; 3]>, String> {
    let normal = profile_normal(points)?;
    let frame = Frame::from_z(points[0], normal, [1., 0., 0.])?;
    let ring = points
        .iter()
        .map(|p| {
            let q = frame.inverse_point(*p);
            P2(q[0], q[1])
        })
        .collect::<Vec<_>>();
    if geom::area(&ring).abs() < EPS {
        return Err("Profile has no area in its best-fit plane".into());
    }
    for i in 0..ring.len() {
        for j in i + 1..ring.len() {
            if j == i + 1 || (i == 0 && j == ring.len() - 1) {
                continue;
            }
            let (a, b, c, d) = (ring[i], ring[(i + 1) % ring.len()], ring[j], ring[(j + 1) % ring.len()]);
            let side = |a: P2, b: P2, p: P2| (b - a).cross(p - a);
            let touch = geom::dist_to_segment(a, c, d) < EPS
                || geom::dist_to_segment(b, c, d) < EPS
                || geom::dist_to_segment(c, a, b) < EPS
                || geom::dist_to_segment(d, a, b) < EPS;
            if touch || (side(a, b, c) * side(a, b, d) < 0. && side(c, d, a) * side(c, d, b) < 0.) {
                return Err("Profile self-intersects in its best-fit projection".into());
            }
        }
    }
    let mut triangles = geom::triangulate(&ring);
    if geom::area(&ring) < 0. {
        for face in &mut triangles {
            face.swap(1, 2);
        }
    }
    if triangles.len() != points.len() - 2 {
        return Err("Profile could not be triangulated as a simple closed chain".into());
    }
    // Ear clipping returns CCW triangles in the projection; lift their original 3D vertices unchanged.
    Ok(triangles)
}
/// How many cells a warped four-point profile's surface is cut into each way. Its sixty-four cells turn a few degrees each
/// where a twisted panel's two triangles would fold along a diagonal; each cell's two triangles lie within a sixty-fourth of
/// the twist off the true surface.
pub const WARP_STEPS: usize = 8;
/// The most vertices and triangles a form has; a builder that would make more says so before it starts.
pub(super) const MAX_VERTICES: usize = 4096;
pub(super) const MAX_FACES: usize = 20000;
pub(super) const BUDGET: &str = "Adaptive form exceeds the geometry budget";
/// How far, in mm, a four-point profile's corners may lie off the plane that best fits them and it still be flat: two
/// triangles, as before. A hundredth of a millimetre is below anything a drawing shows and above what rounding leaves.
const WARP_TOL: f64 = 0.01;
/// A closed profile's face: the profile's points first, in their order, then any points inside it or along its edges; its
/// triangles, wound as the profile runs; and its border as a loop through those points, from the first.
struct Surface {
    vertices: Vec<P3>,
    triangles: Vec<[usize; 3]>,
    rim: Vec<usize>,
}
/// The face a closed profile spans: flat, the triangles `cap` cuts it into; a four-point profile whose corners don't lie in one
/// plane, the curved surface they span ([`warped_quad`]); a longer one with four corners, the surface its sides span
/// ([`warped_loop`]) when it has `budget` vertices or fewer, else flat.
fn surface(points: &[P3], budget: usize) -> Result<Surface, String> {
    let triangles = cap(points)?;
    Ok(warped_quad(points).or_else(|| warped_loop(points, budget)).unwrap_or_else(|| Surface {
        vertices: points.to_vec(),
        triangles,
        rim: (0..points.len()).collect(),
    }))
}
fn lerp(a: P3, b: P3, t: f64) -> P3 {
    add(a, mul(sub(b, a), t))
}
/// Whether `points` lie in one plane, within [`WARP_TOL`] of the plane that best fits them.
fn flat(points: &[P3]) -> bool {
    let Ok(normal) = profile_normal(points) else { return true };
    let centre = mul(points.iter().copied().fold([0.; 3], add), 1. / points.len() as f64);
    points.iter().all(|p| dot(sub(*p, centre), normal).abs() <= WARP_TOL)
}
/// The four points of a closed loop it turns at most sharply, in its order, when they stand out as its corners: each turns at
/// least 20 degrees and twice as much as any other point. A loop of four points has those four.
fn corners(points: &[P3]) -> Option<[usize; 4]> {
    let n = points.len();
    if n == 4 {
        return Some([0, 1, 2, 3]);
    }
    if n < 4 {
        return None;
    }
    let turn = |k: usize| match (unit(sub(points[k], points[(k + n - 1) % n])), unit(sub(points[(k + 1) % n], points[k]))) {
        (Ok(u), Ok(v)) => dot(u, v).clamp(-1., 1.).acos(),
        _ => 0.,
    };
    let turns: Vec<f64> = (0..n).map(turn).collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| turns[*b].total_cmp(&turns[*a]).then(a.cmp(b)));
    let least = turns[order[3]];
    let most_else = order.get(4).map_or(0., |k| turns[*k]);
    if least < 20f64.to_radians() || least < 2. * most_else {
        return None;
    }
    let mut c = [order[0], order[1], order[2], order[3]];
    c.sort_unstable();
    Some(c)
}
/// The face a closed loop of points (`rim`) spans when four of them are its corners and opposite sides have as many points:
/// the surface each side runs across to the side opposite (Coons's patch of the four sides, a bilinear patch when they are
/// straight), its points inside in the grid the sides make. Those points, and the triangles over the loop's points (numbered
/// as in it) and then them, wound as the loop runs. None when the sides don't pair up, the loop and its inside would be more
/// than `budget` vertices, or the patch folds over itself seen square to the loop.
fn coons(rim: &[P3], [c0, c1, c2, c3]: [usize; 4], budget: usize) -> Option<(Vec<P3>, Vec<[usize; 3]>)> {
    let n = rim.len();
    if !(c0 < c1 && c1 < c2 && c2 < c3 && c3 < n) {
        return None;
    }
    let (a, b) = (c1 - c0, c2 - c1);
    if c3 - c2 != a || n - (c3 - c0) != b || n + a.saturating_sub(1) * b.saturating_sub(1) > budget {
        return None;
    }
    // Grid place (i, j), 0..=a along its first side and 0..=b up its second, on the loop: its place in it.
    let border = |i: usize, j: usize| -> Option<usize> {
        if j == 0 {
            Some((c0 + i) % n)
        } else if i == a {
            Some((c1 + j) % n)
        } else if j == b {
            Some((c2 + a - i) % n)
        } else if i == 0 {
            Some((c3 + b - j) % n)
        } else {
            None
        }
    };
    let p = |i: usize, j: usize| border(i, j).map_or([0.; 3], |k| rim[k]);
    let (p00, p10, p11, p01) = (rim[c0], rim[c1], rim[c2], rim[c3]);
    let mut inside = Vec::with_capacity(a.saturating_sub(1) * b.saturating_sub(1));
    for i in 1..a {
        for j in 1..b {
            let (u, v) = (i as f64 / a as f64, j as f64 / b as f64);
            let ruled = add(add(mul(p(i, 0), 1. - v), mul(p(i, b), v)), add(mul(p(0, j), 1. - u), mul(p(a, j), u)));
            let bilinear = add(add(mul(p00, (1. - u) * (1. - v)), mul(p10, u * (1. - v))), add(mul(p11, u * v), mul(p01, (1. - u) * v)));
            inside.push(sub(ruled, bilinear));
        }
    }
    let index = |i: usize, j: usize| border(i, j).unwrap_or_else(|| n + (i - 1) * (b - 1) + (j - 1));
    let mut triangles = Vec::with_capacity(2 * a * b);
    for i in 0..a {
        for j in 0..b {
            let (q0, q1, q2, q3) = (index(i, j), index(i + 1, j), index(i + 1, j + 1), index(i, j + 1));
            triangles.push([q0, q1, q2]);
            triangles.push([q0, q2, q3]);
        }
    }
    // Seen square to the loop, every triangle turns the way the loop does.
    let frame = Frame::from_z(rim[0], profile_normal(rim).ok()?, [1., 0., 0.]).ok()?;
    let seen: Vec<P2> = rim
        .iter()
        .chain(&inside)
        .map(|q| {
            let l = frame.inverse_point(*q);
            P2(l[0], l[1])
        })
        .collect();
    let sign = geom::area(&seen[..n]).signum();
    let folds = triangles.iter().any(|[x, y, z]| (seen[*y] - seen[*x]).cross(seen[*z] - seen[*x]) * sign <= EPS);
    (!folds).then_some((inside, triangles))
}
/// A closed polyline of more than four points that doesn't lie in one plane and has four corners ([`corners`]) whose opposite
/// sides have as many points, as the border of a six- or a nine-point panel does: the curved surface its sides span
/// ([`coons`]), each of its segments cut into [`WARP_STEPS`] (fewer on a loop of more than eight points, so it is cut into
/// about 64 round), of at most `budget` vertices. None for any other.
fn warped_loop(points: &[P3], budget: usize) -> Option<Surface> {
    let n = points.len();
    if n <= 4 || flat(points) {
        return None;
    }
    let found = corners(points)?;
    let m = (64 / n).clamp(1, WARP_STEPS);
    let mut vertices = points.to_vec();
    let mut rim = Vec::with_capacity(n * m);
    for k in 0..n {
        rim.push(k);
        for s in 1..m {
            vertices.push(lerp(points[k], points[(k + 1) % n], s as f64 / m as f64));
            rim.push(vertices.len() - 1);
        }
    }
    let ring: Vec<P3> = rim.iter().map(|i| vertices[*i]).collect();
    let (inside, triangles) = coons(&ring, found.map(|k| k * m), budget)?;
    let base = vertices.len();
    vertices.extend(inside);
    let triangles = triangles.into_iter().map(|t| t.map(|q| if q < rim.len() { rim[q] } else { base + q - rim.len() })).collect();
    Some(Surface { vertices, triangles, rim })
}
/// A four-point profile whose corners don't lie in one plane, as the surface that spans them straight along both ways (the
/// bilinear patch, a hyperbolic paraboloid: what a twisted panel is), cut into [`WARP_STEPS`] by [`WARP_STEPS`] cells. None
/// for a flat one (within [`WARP_TOL`]), any other number of points, or one that isn't convex seen square to its best-fit
/// plane, whose patch would fold over itself: two triangles are what that one has.
fn warped_quad(points: &[P3]) -> Option<Surface> {
    let [p0, p1, p2, p3] = <[P3; 4]>::try_from(points).ok()?;
    let normal = profile_normal(points).ok()?;
    let centre = mul(points.iter().copied().fold([0.; 3], add), 0.25);
    if points.iter().all(|p| dot(sub(*p, centre), normal).abs() <= WARP_TOL) {
        return None;
    }
    let frame = Frame::from_z(p0, normal, [1., 0., 0.]).ok()?;
    let ring: Vec<P2> = points
        .iter()
        .map(|p| {
            let q = frame.inverse_point(*p);
            P2(q[0], q[1])
        })
        .collect();
    let turns: Vec<f64> = (0..4).map(|i| (ring[(i + 1) % 4] - ring[i]).cross(ring[(i + 2) % 4] - ring[(i + 1) % 4])).collect();
    if !(turns.iter().all(|t| *t > EPS) || turns.iter().all(|t| *t < -EPS)) {
        return None;
    }
    let m = WARP_STEPS;
    // The patch's point a fraction `s` of the way from p0 to p1 and `t` from p0 to p3: straight along both.
    let at = |i: usize, j: usize| {
        let (s, t) = (i as f64 / m as f64, j as f64 / m as f64);
        add(add(mul(p0, (1. - s) * (1. - t)), mul(p1, s * (1. - t))), add(mul(p2, s * t), mul(p3, (1. - s) * t)))
    };
    let mut vertices = points.to_vec();
    let mut index = vec![vec![0; m + 1]; m + 1];
    for (i, column) in index.iter_mut().enumerate() {
        for (j, slot) in column.iter_mut().enumerate() {
            *slot = match (i, j) {
                (0, 0) => 0,
                (i, 0) if i == m => 1,
                (i, j) if i == m && j == m => 2,
                (0, j) if j == m => 3,
                _ => {
                    vertices.push(at(i, j));
                    vertices.len() - 1
                }
            };
        }
    }
    // Counter-clockwise in (s, t) as the profile p0, p1, p2, p3 is, so each triangle winds as it does.
    let mut triangles = Vec::with_capacity(2 * m * m);
    for i in 0..m {
        for j in 0..m {
            let (a, b, c, d) = (index[i][j], index[i + 1][j], index[i + 1][j + 1], index[i][j + 1]);
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
    }
    // From p0 along to p1, up to p2, back to p3 and down to p0.
    let mut rim = Vec::with_capacity(4 * m);
    rim.extend((0..m).map(|i| index[i][0]));
    rim.extend((0..m).map(|j| index[m][j]));
    rim.extend((0..m).map(|k| index[m - k][m]));
    rim.extend((0..m).map(|k| index[0][m - k]));
    Some(Surface { vertices, triangles, rim })
}
/// Whether the way a profile extrudes when it is given none (square to it, turned to point up, else north, else east) runs
/// the way its points wind (their right-hand normal); none when they don't wind, being in a line.
pub fn sense(points: &[P3]) -> Option<bool> {
    Some(dot(profile_normal(points).ok()?, super::frame::newell(points)?) > 0.)
}
pub fn patch(curve: &Curve) -> Result<Mesh, String> {
    if !curve.closed {
        return Err("Patch requires a closed curve chain".into());
    }
    let face = surface(&curve.samples(), MAX_VERTICES)?;
    Mesh { vertices: face.vertices, faces: face.triangles, closed: false }.checked()
}
/// The solid a closed profile sweeps `distance` mm along `direction`, or, given none, square to the profile: up, else north,
/// else east, unless `sense` says which way round its points' loop the family's goes (true: the way they wind), which a placed
/// instance keeps. Its vertices are the profile's points, then their copies, then the points inside its faces. An open profile
/// sweeps a surface instead ([`band`]).
pub fn extrude(curve: &Curve, distance: f64, direction: Option<P3>, sense: Option<bool>) -> Result<Mesh, String> {
    if !distance.is_finite() || distance.abs() < EPS {
        return Err("Extrusion distance must be finite and nonzero".into());
    }
    if !curve.closed {
        return band(curve, distance, direction, sense);
    }
    let base = curve.samples();
    let n = base.len();
    let direction = match direction {
        Some(d) => unit(d)?,
        None => {
            let normal = profile_normal(&base)?;
            match (sense, super::frame::newell(&base)) {
                (Some(along), Some(winds)) if (dot(normal, winds) > 0.) != along => mul(normal, -1.),
                _ => normal,
            }
        }
    };
    let offset = mul(direction, distance);
    // Its face twice, at its base and its top.
    let face = surface(&base, MAX_VERTICES / 2)?;
    let inside = face.vertices.len() - n;
    // A flat profile's: its points, then their copies. A curved face's points inside it come after, the base's then the top's.
    let bottom = |q: usize| if q < n { q } else { n + q };
    let top = |q: usize| if q < n { n + q } else { n + inside + q };
    let mut vertices = base.clone();
    vertices.extend(base.iter().map(|p| add(*p, offset)));
    vertices.extend(face.vertices[n..].iter().copied());
    vertices.extend(face.vertices[n..].iter().map(|p| add(*p, offset)));
    let mut faces = Vec::new();
    for [a, b, c] in &face.triangles {
        faces.push([bottom(*a), bottom(*c), bottom(*b)]);
        faces.push([top(*a), top(*b), top(*c)]);
    }
    for (k, i) in face.rim.iter().enumerate() {
        let j = face.rim[(k + 1) % face.rim.len()];
        faces.push([bottom(*i), bottom(j), top(j)]);
        faces.push([bottom(*i), top(j), top(*i)]);
    }
    Mesh { vertices, faces, closed: true }.checked()
}
/// The surface an open profile sweeps `distance` mm along `direction`, no caps: a side of two triangles a segment, its vertices
/// the profile's points, then their copies. Given no direction: square to the plane the profile bends in, turned by `sense`
/// as a closed one is; a straight one, its first point's Z laid square to it (where it was drawn: up from a level work plane).
fn band(curve: &Curve, distance: f64, direction: Option<P3>, sense: Option<bool>) -> Result<Mesh, String> {
    let base = curve.samples();
    let n = base.len();
    if n < 2 {
        return Err("An open profile needs two points".into());
    }
    if 2 * n > MAX_VERTICES {
        return Err(BUDGET.into());
    }
    let direction = match direction {
        Some(d) => unit(d)?,
        None => {
            let (first, last) = (base[0], base[n - 1]);
            let far = base.iter().copied().max_by(|a, b| norm(sub(*a, first)).total_cmp(&norm(sub(*b, first)))).unwrap_or(last);
            let along = unit(sub(far, first))?;
            let bends = base.iter().any(|p| norm(super::frame::project(sub(*p, first), along)) > WARP_TOL);
            if bends {
                let normal = profile_normal(&base)?;
                match (sense, super::frame::newell(&base)) {
                    (Some(way), Some(winds)) if (dot(normal, winds) > 0.) != way => mul(normal, -1.),
                    _ => normal,
                }
            } else {
                let up = curve.controls.first().map_or([0., 0., 1.], |f| f.z);
                let square = super::frame::project(up, along);
                if norm(square) < EPS { super::frame::fallback(along) } else { unit(square)? }
            }
        }
    };
    let offset = mul(direction, distance);
    let mut vertices = base.clone();
    vertices.extend(base.iter().map(|p| add(*p, offset)));
    let mut faces = Vec::with_capacity(2 * (n - 1));
    for i in 0..n - 1 {
        faces.push([i, i + 1, n + i + 1]);
        faces.push([i, n + i + 1, n + i]);
    }
    Mesh { vertices, faces, closed: false }.checked()
}
/// How near each other, of the whole, a place along a loft's profiles is taken for a spline's point.
const SAME_PLACE: f64 = 1e-6;

/// The parameters every profile of a loft is sampled at: the union of each one's own (a polyline's corners, each of its spans
/// cut into `cut`; a Bezier's 64; a circle's, an arc's or an ellipse's [`super::Conic::steps`]; a spline's [`spline::steps`] a span),
/// so every corner is kept even where the profiles have different numbers of points. A spline's are counted as if its spans
/// were even; those no other line needs then move to where the spans fall ([`moved`]). So how many there are goes by the
/// profiles' numbers of points alone, and a loft that flexes keeps its faces and what is hosted on them. A closed loft's
/// without its last, which is its first.
fn correspondence(profiles: &[Curve], closed: bool, cut: usize) -> Result<Vec<f64>, String> {
    // Those that stay where they are, and all of them.
    let (mut fixed, mut parameters) = (vec![0., 1.], vec![0., 1.]);
    let mut splines: Vec<Vec<f64>> = Vec::new();
    for c in profiles {
        let spans = spline::spans(c.controls.len(), c.closed);
        let n = if let Some(conic) = &c.conic {
            conic.steps()
        } else if c.bezier {
            64
        } else if c.spline {
            splines.push(spline::Spline::through(&c.origins(), c.closed).at_points());
            spans * spline::steps(spans, c.closed)
        } else {
            spans * cut
        };
        let even = |n: usize| (1..n).map(move |i| i as f64 / n as f64);
        parameters.extend(even(n));
        // A polyline is straight between its corners: only they have to stay.
        match (c.spline, c.bends()) {
            (true, _) => {}
            (_, true) => fixed.extend(even(n)),
            _ => fixed.extend(even(spans)),
        }
    }
    for list in [&mut fixed, &mut parameters] {
        list.sort_by(f64::total_cmp);
        list.dedup_by(|a, b| (*a - *b).abs() < 1e-10);
    }
    if parameters.len() - usize::from(closed) > 256 {
        return Err("Loft correspondence exceeds 256 samples per profile".into());
    }
    if !splines.is_empty() {
        parameters = moved(&parameters, &fixed, &splines);
    }
    if closed {
        parameters.pop();
    }
    Ok(parameters)
}
/// A place along a loft's profiles they are sampled at.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// Anywhere will do.
    Free,
    /// Another line's own, where it stays.
    Fixed,
    /// On a point of a spline.
    Point,
}
/// A loft's `parameters`, those that aren't `fixed` moved to where its `splines` (the parameters of each one's points) need
/// them: with no other line among the profiles, where on the mean of the splines their spans fall; then the nearest free one
/// onto each point of each spline, so the loft runs through it. It comes from between the same two fixed ones, so there are as
/// many between any two of those as there were; and where a place already on a point is nearer, that one does for both, or
/// splines with points almost beside each other would leave the rest of the loft bare. No two are alike; they come in order.
fn moved(parameters: &[f64], fixed: &[f64], splines: &[Vec<f64>]) -> Vec<f64> {
    let is_fixed = |t: f64| fixed.iter().any(|f| (f - t).abs() < 1e-10);
    let mut held: Vec<(f64, Place)> = parameters.iter().map(|t| (*t, if is_fixed(*t) { Place::Fixed } else { Place::Free })).collect();
    // A straight line has no place of its own but its ends', and so leaves the splines theirs.
    if fixed.len() == 2 {
        for (t, _) in held.iter_mut().filter(|p| p.1 == Place::Free) {
            let on = |at: &Vec<f64>| {
                let q = *t * at.len().saturating_sub(1) as f64;
                let i = q.floor() as usize;
                let from = at.get(i).copied().unwrap_or(1.);
                from + (at.get(i + 1).copied().unwrap_or(1.) - from) * (q - i as f64)
            };
            *t = splines.iter().map(on).sum::<f64>() / splines.len() as f64;
        }
    }
    for at in splines {
        for knot in at.iter().skip(1).take(at.len().saturating_sub(2)) {
            let next = fixed.partition_point(|f| f <= knot);
            let (low, high) = (next.checked_sub(1).and_then(|i| fixed.get(i)), fixed.get(next));
            let (Some(low), Some(high)) = (low, high) else { continue };
            let nearest = |place: Place, held: &[(f64, Place)]| {
                let of = held.iter().enumerate().filter(|(_, p)| p.1 == place && (place != Place::Free || (p.0 > *low && p.0 < *high)));
                of.map(|(i, p)| (i, (p.0 - knot).abs())).min_by(|a, b| a.1.total_cmp(&b.1))
            };
            if nearest(Place::Fixed, &held).is_some_and(|(_, far)| far <= SAME_PLACE) {
                continue;
            }
            let Some((free, far)) = nearest(Place::Free, &held) else { continue };
            if nearest(Place::Point, &held).is_none_or(|(_, there)| there > far.max(SAME_PLACE)) {
                held[free] = (*knot, Place::Point);
            }
        }
    }
    let mut out: Vec<f64> = held.into_iter().map(|p| p.0).collect();
    out.sort_by(f64::total_cmp);
    out
}
/// How far apart a loft's profiles are, each from the next, as the splines across it are spaced: the mean of the distances
/// between their points at the same place, read at even places along them, both ends of each straight span and three times a
/// curved one. What Revit 2024 spaces a loft's profiles by (measured on lines, squares and splines through three points).
pub(super) fn apart(profiles: &[Curve]) -> Vec<f64> {
    let places = profiles
        .iter()
        .map(|c| {
            // A circle, an arc or an ellipse by its quarters, or its ends.
            let spans = if c.bezier { 1 } else { spline::spans(c.controls.len(), c.closed) };
            spans * if c.bends() { 3 } else { 1 }
        })
        .max()
        .unwrap_or(1)
        .max(1);
    let read = |c: &Curve| -> Vec<P3> {
        let walk = c.walk();
        (0..if c.closed { places } else { places + 1 }).map(|i| walk.point(i as f64 / places as f64)).collect()
    };
    let read: Vec<Vec<P3>> = profiles.iter().map(read).collect();
    read.windows(2).map(|w| w[0].iter().zip(&w[1]).map(|(a, b)| norm(sub(*b, *a))).sum::<f64>() / w[0].len().max(1) as f64).collect()
}
/// Whether two rows of a loft, point for point, bound a cell whose corners don't lie in one plane (its middle more than
/// [`WARP_TOL`] off the diagonal its two triangles fold along).
fn twisted(rows: &[Vec<P3>], closed: bool) -> bool {
    rows.windows(2).any(|w| {
        let n = w[0].len().min(w[1].len());
        (0..if closed { n } else { n.saturating_sub(1) }).any(|i| {
            let j = (i + 1) % n;
            let (a, b, c, d) = (w[0][i], w[0][j], w[1][j], w[1][i]);
            unit(cross(sub(c, a), sub(d, b))).is_ok_and(|normal| dot(sub(add(a, c), add(b, d)), normal).abs() / 4. > WARP_TOL)
        })
    })
}
/// A loft's rows: its profiles' (`rows`), and `cut` - 1 more in each gap between two of them: straight from one profile's point
/// to the next's, or, with `gaps` (how far apart the profiles are, [`apart`]), along the spline through all the profiles' points
/// at that place.
fn across(rows: &[Vec<P3>], cut: usize, gaps: Option<&[f64]>) -> Vec<Vec<P3>> {
    if cut <= 1 || rows.len() < 2 {
        return rows.to_vec();
    }
    let n = rows[0].len();
    let columns: Vec<spline::Spline> =
        gaps.map(|gaps| (0..n).map(|i| spline::Spline::spaced(rows.iter().map(|r| r[i]).collect(), gaps)).collect()).unwrap_or_default();
    let mut out = Vec::with_capacity((rows.len() - 1) * cut + 1);
    for g in 0..rows.len() - 1 {
        for s in 0..cut {
            let f = s as f64 / cut as f64;
            out.push(match columns.as_slice() {
                [] => (0..n).map(|i| lerp(rows[g][i], rows[g + 1][i], f)).collect(),
                smooth => smooth.iter().map(|c| c.within(g, f).0).collect(),
            });
        }
    }
    out.push(rows[rows.len() - 1].clone());
    out
}
/// Where in a loft's rim, sampled at `parameters`, closed polyline `c`'s four corners ([`corners`]) are; none for a curve
/// that bends or a loop without four.
fn loop_corners(c: &Curve, parameters: &[f64]) -> Option<[usize; 4]> {
    if c.bends() || !c.closed {
        return None;
    }
    let points: Vec<P3> = c.controls.iter().map(|f| f.origin).collect();
    let segments = points.len() as f64;
    let found = corners(&points)?;
    let mut out = [0; 4];
    for (slot, k) in out.iter_mut().zip(found) {
        let t = k as f64 / segments;
        *slot = parameters.iter().position(|p| (p - t).abs() < 1e-9)?;
    }
    Some(out)
}
/// The most profiles a loft is made through.
pub(super) const MAX_LOFT_PROFILES: usize = 64;

/// Why a loft of `count` profiles, more than [`MAX_LOFT_PROFILES`], is refused.
pub(super) fn too_many_profiles(count: usize) -> String {
    format!("A loft has at most {MAX_LOFT_PROFILES} profiles, and this one has {count}: loft through fewer")
}

/// `profiles`, a loft's, with each circle and ellipse begun and run round as its neighbour is ([`super::Conic::begun`]): it has no
/// corner to begin at, and where it was drawn from says nothing, so a loft that joined it from there would turn on itself. The
/// neighbour is the one towards the first profile that isn't one, or, when all are, towards the first of them.
fn begun_together(profiles: &[Curve]) -> Vec<Curve> {
    let mut out = profiles.to_vec();
    let round = |c: &Curve| c.closed && c.conic.is_some();
    let from = profiles.iter().position(|c| !round(c)).unwrap_or(0);
    let after = (from + 1..out.len()).map(|i| (i, i - 1));
    let before = (0..from).rev().map(|i| (i, i + 1));
    for (i, beside) in after.chain(before) {
        if !round(&out[i]) {
            continue;
        }
        let steps = super::conic::TURN_STEPS;
        let ring: Vec<P3> = (0..steps).map(|k| out[beside].point(k as f64 / steps as f64)).collect();
        let middle = mul(ring.iter().copied().fold([0.; 3], add), 1. / steps as f64);
        let Some(normal) = super::frame::newell(&ring) else { continue };
        let about: Vec<P3> = ring.iter().map(|p| sub(*p, middle)).collect();
        out[i].conic = out[i].conic.map(|c| c.begun(&about, normal));
    }
    out
}

/// The surface or solid through `profiles` in order: each point of one joined to the point at the same place along the next
/// (by its parameter, every profile's corners kept). Through three profiles or more, of whatever lines they are, it runs along
/// the spline through them, as Revit's, so it is smooth from one to the next (and, as Revit's, passes through itself where that
/// spline swings past the middle of a much narrower profile); between two, straight. Where a cell of it is twisted or a closed loft's end loop isn't flat, it is cut finer ([`WARP_STEPS`] each way, a loft through
/// two straight lines then being the curved surface a four-point panel spans), its ends' faces the surfaces their four corners
/// span ([`coons`]); a loft that can't be (an end loop without four corners) is built as before, its ends flat.
pub fn loft(profiles: &[Curve]) -> Result<Mesh, String> {
    if profiles.len() > MAX_LOFT_PROFILES {
        return Err(too_many_profiles(profiles.len()));
    }
    if profiles.len() < 2 {
        return Err("A loft needs two or more profiles".into());
    }
    let closed = profiles[0].closed;
    if profiles.iter().any(|c| c.closed != closed) {
        return Err("Loft profiles must all be open or all closed".into());
    }
    let begun = begun_together(profiles);
    let profiles = begun.as_slice();
    let sample = |parameters: &[f64]| -> Vec<Vec<P3>> {
        profiles.iter().map(|c| c.walk()).map(|c| parameters.iter().map(|t| c.point(*t)).collect()).collect()
    };
    let plain = correspondence(profiles, closed, 1)?;
    let rows = sample(&plain);
    let ends = [&profiles[0], &profiles[profiles.len() - 1]];
    // Three or more join along splines, which may twist between profiles that don't.
    let built = if profiles.len() >= 3 { across(&rows, SPLINE_STEPS, Some(&apart(profiles))) } else { rows.clone() };
    let warped = twisted(&built, closed) || (closed && ends.iter().any(|c| !flat(&c.samples())));
    if warped
        && let Ok(parameters) = correspondence(profiles, closed, WARP_STEPS)
        && let Ok(mesh) = lofted(profiles, &sample(&parameters), &parameters, closed, WARP_STEPS)
    {
        return Ok(mesh);
    }
    lofted(profiles, &rows, &plain, closed, 1)
}
/// A loft's mesh from its profiles sampled at `parameters` (`rows`, one a profile), with `cut` rows a gap between them
/// (where it runs smoothly [`SPLINE_STEPS`], or half as many, and half again, while the budget has no room for them); a closed one's ends are the faces its end loops span: cut finer, the
/// surfaces their four corners span ([`coons`]); else flat.
fn lofted(profiles: &[Curve], rows: &[Vec<P3>], parameters: &[f64], closed: bool, cut: usize) -> Result<Mesh, String> {
    let smooth = profiles.len() >= 3;
    let fits = |between: usize| parameters.len() * (rows.len().saturating_sub(1) * between + 1) <= MAX_VERTICES;
    let mut between = if smooth { SPLINE_STEPS } else { cut.max(1) };
    while smooth && between > 1 && !fits(between) {
        between /= 2;
    }
    if !fits(between) {
        return Err(BUDGET.into());
    }
    let gaps = smooth.then(|| apart(profiles));
    let rows = across(rows, between, gaps.as_deref());
    let (n, count) = (parameters.len(), rows.len());
    if n < 2 || count < 2 {
        return Err("A loft needs two profiles of two points each".into());
    }
    let mut vertices: Vec<P3> = rows.concat();
    let mut faces = Vec::new();
    for p in 0..count - 1 {
        for i in 0..if closed { n } else { n - 1 } {
            let j = (i + 1) % n;
            let (a, b, c, d) = (p * n + i, p * n + j, (p + 1) * n + j, (p + 1) * n + i);
            faces.push([a, b, c]);
            faces.push([a, c, d]);
        }
    }
    if closed {
        let last = profiles.len() - 1;
        for (first, row, profile) in [(true, 0, &profiles[0]), (false, count - 1, &profiles[last])] {
            let offset = row * n;
            let rim = vertices[offset..offset + n].to_vec();
            let (inside, triangles) = if cut > 1 {
                // What the sides and the end before left of the budget, with this end's loop, already counted.
                let room = (MAX_VERTICES + n).saturating_sub(vertices.len());
                loop_corners(profile, parameters).and_then(|c| coons(&rim, c, room)).ok_or("A finer loft's end has no four corners")?
            } else {
                (Vec::new(), cap(&rim)?)
            };
            let base = vertices.len();
            vertices.extend(inside);
            let at = |q: usize| if q < n { offset + q } else { base + q - n };
            for [a, b, c] in triangles {
                faces.push(if first { [at(a), at(c), at(b)] } else { [at(a), at(b), at(c)] });
            }
        }
    }
    Mesh { vertices, faces, closed }.checked()
}
