//! Fit a similarity, affine map or homography in coordinates relative to the references.

use super::Control;
use crate::geom::P2;
use crate::model::MAX_COORD;

const EPS: f64 = 1e-10;
const DEGENERATE: &str = "reference points must be distinct and form a nondegenerate calibration";

#[derive(Clone, Copy, Debug)]
struct Basis {
    origin: P2,
    x: P2,
    y: P2,
    det: f64,
}

impl Basis {
    fn new(origin: P2, x: P2, y: P2) -> Result<Self, String> {
        let span = x.length().max(y.length()).max((x - y).length());
        let det = x.cross(y);
        if span <= EPS || det.abs() <= EPS * span * span {
            return Err(DEGENERATE.into());
        }
        Ok(Self { origin, x, y, det })
    }

    fn coordinates(&self, p: P2) -> P2 {
        let d = p - self.origin;
        P2(d.cross(self.y) / self.det, self.x.cross(d) / self.det)
    }

    fn barycentric(&self, p: P2) -> [f64; 3] {
        let P2(x, y) = self.coordinates(p);
        [1.0 - x - y, x, y]
    }
}

#[derive(Clone, Copy, Debug)]
struct Mapping {
    from: Basis,
    to: Basis,
    weights: [f64; 2],
}

impl Mapping {
    fn at(&self, p: P2) -> Option<P2> {
        let P2(x, y) = self.from.coordinates(p);
        let [a, b] = self.weights;
        let (u, v) = ((a - 1.0) * x, (b - 1.0) * y);
        let divisor = 1.0 + u + v;
        if !divisor.is_finite() || divisor <= EPS * (1.0 + u.abs() + v.abs()) {
            return None;
        }
        let point = self.to.origin + self.to.x * (a * x / divisor) + self.to.y * (b * y / divisor);
        point.is_finite().then_some(point)
    }
}

/// The invertible portion of the rectification containing the reference points.
#[derive(Clone, Copy, Debug)]
pub struct Transform {
    forward: Mapping,
    inverse: Mapping,
}

impl Transform {
    /// From original image pixels to the host face's stored chart coordinates.
    pub fn uv(&self, pixel: P2) -> Option<P2> {
        self.forward.at(pixel)
    }

    /// From the host face's stored chart coordinates to original image pixels.
    pub fn pixel(&self, uv: P2) -> Option<P2> {
        self.inverse.at(uv)
    }
}

/// Two reference pairs give a similarity with pixel Y down. A third determines the affine basis,
/// and a fourth determines the relative projective weights of that basis.
pub fn fit(controls: &[Control]) -> Result<Transform, String> {
    let [a, b, rest @ ..] = controls else { return Err("a face image needs two to four reference pairs".into()) };
    if rest.len() > 2 {
        return Err("a face image needs two to four reference pairs".into());
    }
    let within = |p: P2| p.is_finite() && p.0.abs().max(p.1.abs()) <= MAX_COORD;
    if controls.iter().any(|c| !within(c.uv) || !within(c.pixel) || c.pixel.0 < 0.0 || c.pixel.1 < 0.0) {
        return Err("reference pairs must use finite, bounded face coordinates and nonnegative image pixels".into());
    }
    let dx = b.pixel - a.pixel;
    let du = b.uv - a.uv;
    let (dy, dv) = rest.first().map_or_else(|| (dx.perp(), du.perp() * -1.0), |c| (c.pixel - a.pixel, c.uv - a.uv));
    let pixel = Basis::new(a.pixel, dx, dy)?;
    let uv = Basis::new(a.uv, du, dv)?;
    let weights = if let Some(d) = rest.get(1) { projective_weights(&pixel, &uv, *d)? } else { [1.0; 2] };
    let transform = Transform {
        forward: Mapping { from: pixel, to: uv, weights },
        inverse: Mapping { from: uv, to: pixel, weights: weights.map(|w| 1.0 / w) },
    };
    if controls.iter().any(|c| transform.uv(c.pixel).is_none() || transform.pixel(c.uv).is_none()) {
        return Err(DEGENERATE.into());
    }
    Ok(transform)
}

/// A homography in barycentric coordinates scales each coordinate. Fit the scale ratios at the
/// fourth point; a sign change between the three basis vertices would put a pole between them.
fn projective_weights(pixel: &Basis, uv: &Basis, d: Control) -> Result<[f64; 2], String> {
    let source = pixel.barycentric(d.pixel);
    let target = uv.barycentric(d.uv);
    if source.iter().chain(&target).any(|x| x.abs() <= EPS) {
        return Err(DEGENERATE.into());
    }
    let [w, x, y] = std::array::from_fn(|i| target[i] / source[i]);
    let weights = [x / w, y / w];
    if weights.iter().any(|w| *w <= 0.0) {
        return Err("the perspective mapping crosses infinity between reference points; check their pairing".into());
    }
    Ok(weights)
}
