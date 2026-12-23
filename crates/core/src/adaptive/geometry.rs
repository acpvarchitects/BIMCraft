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
    // Cut as caps always were, so a form keeps its triangles and what is hosted on them; but where that leaves a flat triangle
    // (a point sampled along a side, off it by rounding alone, as a loft's end has where its other profile has a corner, cut
    // off as a sliver), ears only at corners that turn, so none comes out flat.
    let plain = geom::triangulate(&ring);
    let sliver = |t: &[usize; 3]| norm(cross(sub(points[t[1]], points[t[0]]), sub(points[t[2]], points[t[0]]))) < EPS;
    let mut triangles =
        if plain.len() + 2 == points.len() && !plain.iter().any(sliver) { plain } else { geom::triangulate_turning(&ring, 1e-9) };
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
/// A form's mesh as its builder lays it out, so that its faces can be read from it by name (`faces.rs`): its sides as grids and
/// its two ends (a patch's surface the first).
pub(super) struct Laid {
    pub mesh: Mesh,
    pub grids: Vec<Grid>,
    pub ends: [Option<End>; 2],
}
/// A form's sides as a grid of its mesh's vertices: rows from the form's start to its end (round to the first when `around`),
/// each a vertex for each point of its profile as it runs (round to the first when `round`), and between each column and the
/// next a strip. A cell is two triangles: from its row's column to the next, up to the next row's next column (abc), then back
/// to the next row's column (acd); one with two corners the same vertex isn't in the mesh.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Grid {
    pub rows: Vec<Vec<usize>>,
    pub round: bool,
    pub around: bool,
    pub strips: Vec<Strip>,
}
/// A strip of a grid: the span of the profile it lies along, and the profile's parameter (0 to 1 over it) at its column and at
/// the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Strip {
    pub span: usize,
    pub from: f64,
    pub to: f64,
}
/// An end of a form, or a patch's surface: its triangles, by their places in the mesh, and its outline, vertices as it runs.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct End {
    pub faces: Vec<usize>,
    pub rim: Vec<usize>,
}
/// The strips of a grid of `columns` columns (round to the first when `round`), evenly along its profile, `per` a span.
pub(super) fn even(columns: usize, round: bool, per: usize) -> Vec<Strip> {
    let cells = if round { columns } else { columns.saturating_sub(1) };
    let per = per.max(1);
    (0..cells).map(|c| Strip { span: c / per, from: c as f64 / cells as f64, to: (c + 1) as f64 / cells as f64 }).collect()
}
pub fn patch(curve: &Curve) -> Result<Mesh, String> {
    patch_laid(curve).map(|laid| laid.mesh)
}
/// [`patch`], laid out: its one face's triangles and outline.
pub(super) fn patch_laid(curve: &Curve) -> Result<Laid, String> {
    if !curve.closed {
        return Err("Patch requires a closed curve chain".into());
    }
    let face = surface(&curve.samples(), MAX_VERTICES)?;
    let whole = End { faces: (0..face.triangles.len()).collect(), rim: face.rim };
    let mesh = Mesh { vertices: face.vertices, faces: face.triangles, closed: false }.checked()?;
    Ok(Laid { mesh, grids: Vec::new(), ends: [Some(whole), None] })
}
/// The solid a closed profile sweeps `distance` mm along `direction`, or, given none, square to the profile: up, else north,
/// else east, unless `sense` says which way round its points' loop the family's goes (true: the way they wind), which a placed
/// instance keeps. Its vertices are the profile's points, then their copies, then the points inside its faces. An open profile
/// sweeps a surface instead ([`band`]).
pub fn extrude(curve: &Curve, distance: f64, direction: Option<P3>, sense: Option<bool>) -> Result<Mesh, String> {
    extrude_laid(curve, distance, direction, sense).map(|laid| laid.mesh)
}
/// [`extrude`], laid out: its sides a grid of two rows, its base's and its top's, round its face's outline; its base's
/// triangles every other one from the first, its top's those between.
pub(super) fn extrude_laid(curve: &Curve, distance: f64, direction: Option<P3>, sense: Option<bool>) -> Result<Laid, String> {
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
    let rows: Vec<Vec<usize>> = vec![face.rim.iter().map(|q| bottom(*q)).collect(), face.rim.iter().map(|q| top(*q)).collect()];
    let triangles = face.triangles.len();
    let ends = [
        Some(End { faces: (0..triangles).map(|k| 2 * k).collect(), rim: rows[0].clone() }),
        Some(End { faces: (0..triangles).map(|k| 2 * k + 1).collect(), rim: rows[1].clone() }),
    ];
    // Its outline's points, a profile's point then those along the segment from it.
    let sides = Grid { strips: even(face.rim.len(), true, face.rim.len() / n.max(1)), rows, round: true, around: false };
    let mesh = Mesh { vertices, faces, closed: true }.checked()?;
    Ok(Laid { mesh, grids: vec![sides], ends })
}
/// The surface an open profile sweeps `distance` mm along `direction`, no caps: a side of two triangles a segment, its vertices
/// the profile's points, then their copies. Given no direction: square to the plane the profile bends in, turned by `sense`
/// as a closed one is; a straight one, its first point's Z laid square to it (where it was drawn: up from a level work plane).
fn band(curve: &Curve, distance: f64, direction: Option<P3>, sense: Option<bool>) -> Result<Laid, String> {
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
    let sides = Grid { rows: vec![(0..n).collect(), (n..2 * n).collect()], round: false, around: false, strips: even(n, false, 1) };
    let mesh = Mesh { vertices, faces, closed: false }.checked()?;
    Ok(Laid { mesh, grids: vec![sides], ends: [None, None] })
}
/// The parameters every profile of a loft is sampled at: the union of each one's own (a polyline's corners, each of its spans
/// cut into `cut`; a spline's [`spline::steps`] a span; a Bezier's 64), so every corner is kept even where the profiles have
/// different numbers of points; a closed loft's without its last, which is its first.
fn correspondence(profiles: &[Curve], closed: bool, cut: usize) -> Result<Vec<f64>, String> {
    let mut parameters = vec![0.];
    for c in profiles {
        let spans = spline::spans(c.controls.len(), c.closed);
        let n = if c.bezier {
            64
        } else if c.spline {
            spans * spline::steps(spans, c.closed)
        } else {
            spans * cut
        };
        parameters.extend((1..=n).map(|i| i as f64 / n as f64));
    }
    parameters.sort_by(f64::total_cmp);
    parameters.dedup_by(|a, b| (*a - *b).abs() < 1e-10);
    if closed {
        parameters.pop();
    }
    if parameters.len() > 256 {
        return Err("Loft correspondence exceeds 256 samples per profile".into());
    }
    Ok(parameters)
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
/// to the next's, or, `smooth`, along the spline through all the profiles' points at that place.
fn across(rows: &[Vec<P3>], cut: usize, smooth: bool) -> Vec<Vec<P3>> {
    if cut <= 1 || rows.len() < 2 {
        return rows.to_vec();
    }
    let n = rows[0].len();
    let columns: Vec<Vec<P3>> = (0..n).map(|i| rows.iter().map(|r| r[i]).collect()).collect();
    let mut out = Vec::with_capacity((rows.len() - 1) * cut + 1);
    for g in 0..rows.len() - 1 {
        for s in 0..cut {
            let f = s as f64 / cut as f64;
            out.push(
                (0..n)
                    .map(|i| if smooth { spline::span(&columns[i], false, g, f).0 } else { lerp(rows[g][i], rows[g + 1][i], f) })
                    .collect(),
            );
        }
    }
    out.push(rows[rows.len() - 1].clone());
    out
}
/// Where in a loft's rim, sampled at `parameters`, closed polyline `c`'s four corners ([`corners`]) are; none for a spline, a
/// Bezier or a loop without four.
fn loop_corners(c: &Curve, parameters: &[f64]) -> Option<[usize; 4]> {
    if c.bezier || c.spline || !c.closed {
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

/// The surface or solid through `profiles` in order: each point of one joined to the point at the same place along the next
/// (by the fraction of its spans, every profile's corners kept). Between profiles that are all splines, three or more, it runs
/// along the spline through them, so a loft through splines is smooth both ways; between others, straight. Where a cell between
/// two profiles is twisted or a closed loft's end loop isn't flat, it is cut finer ([`WARP_STEPS`] each way, a loft through
/// two straight lines then being the curved surface a four-point panel spans), its ends' faces the surfaces their four corners
/// span ([`coons`]); a loft that can't be (an end loop without four corners) is built as before, its ends flat.
pub fn loft(profiles: &[Curve]) -> Result<Mesh, String> {
    loft_laid(profiles).map(|laid| laid.mesh)
}
/// [`loft`], laid out: its sides a grid of its rows, a column for each parameter its profiles are sampled at, each strip along
/// the span of the first profile it lies on; a closed one's ends, its first profile's face and its last's.
pub(super) fn loft_laid(profiles: &[Curve]) -> Result<Laid, String> {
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
    let sample =
        |parameters: &[f64]| -> Vec<Vec<P3>> { profiles.iter().map(|c| parameters.iter().map(|t| c.point(*t)).collect()).collect() };
    let plain = correspondence(profiles, closed, 1)?;
    let rows = sample(&plain);
    let ends = [&profiles[0], &profiles[profiles.len() - 1]];
    let warped = twisted(&rows, closed) || (closed && ends.iter().any(|c| !flat(&c.samples())));
    if warped
        && let Ok(parameters) = correspondence(profiles, closed, WARP_STEPS)
        && let Ok(laid) = lofted(profiles, &sample(&parameters), &parameters, closed, WARP_STEPS)
    {
        return Ok(laid);
    }
    lofted(profiles, &rows, &plain, closed, 1)
}
/// A loft's mesh from its profiles sampled at `parameters` (`rows`, one a profile), with `cut` rows a gap between them
/// ([`SPLINE_STEPS`] where they are all splines); a closed one's ends are the faces its end loops span: cut finer, the
/// surfaces their four corners span ([`coons`]); else flat.
fn lofted(profiles: &[Curve], rows: &[Vec<P3>], parameters: &[f64], closed: bool, cut: usize) -> Result<Laid, String> {
    let smooth = profiles.len() >= 3 && profiles.iter().all(|c| c.spline);
    let gaps = rows.len().saturating_sub(1) * if smooth { SPLINE_STEPS } else { cut.max(1) };
    if parameters.len() * (gaps + 1) > MAX_VERTICES {
        return Err(BUDGET.into());
    }
    let rows = across(rows, if smooth { SPLINE_STEPS } else { cut }, smooth);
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
    let mut ends = [None, None];
    if closed {
        let last = profiles.len() - 1;
        for (slot, (first, row, profile)) in ends.iter_mut().zip([(true, 0, &profiles[0]), (false, count - 1, &profiles[last])]) {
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
            let from = faces.len();
            for [a, b, c] in triangles {
                faces.push(if first { [at(a), at(c), at(b)] } else { [at(a), at(b), at(c)] });
            }
            *slot = Some(End { faces: (from..faces.len()).collect(), rim: (offset..offset + n).collect() });
        }
    }
    let strips = (0..if closed { n } else { n - 1 })
        .map(|i| {
            let (from, to) = (parameters[i], parameters.get(i + 1).copied().unwrap_or(1.));
            Strip { span: profiles[0].locate((from + to) / 2.).0, from, to }
        })
        .collect();
    let sides = Grid { rows: (0..count).map(|p| (p * n..(p + 1) * n).collect()).collect(), round: closed, around: false, strips };
    let mesh = Mesh { vertices, faces, closed }.checked()?;
    Ok(Laid { mesh, grids: vec![sides], ends })
}
