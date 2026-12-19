//! Rectify into face coordinates at sample time. The same inverse map feeds the
//! depth-tested scene and the drawing of a developed face.

use crate::face::Chart;
use crate::face_image::{FaceImage, Transform, fit};
use crate::geom::P2;
use crate::graphics::Look;
use crate::model::{Element, Id, Model};
use crate::texture::Picture;

use super::face_linework::{PatchClip, bounds};
use super::{Drawing, Part, Prim, View};

#[cfg(test)]
mod tests;

pub(crate) fn visible<'a>(m: &'a Model, look: &'a Look) -> impl Iterator<Item = (Id, Id, &'a FaceImage)> {
    m.rare("faceimage").into_iter().filter_map(|id| {
        let Element::FaceImage(a) = m.elements.get(id)? else { return None };
        let host = m.elements.id(a.host)?;
        (look.shows(id) && look.shows(host) && a.opacity > 0.0 && a.picture.is_some()).then_some((id, host, a))
    })
}

pub(crate) struct Photo {
    source: Picture,
    inverse: Transform,
    pub(crate) alpha: u8,
    quad: [P2; 4],
    pub(crate) bounds: [P2; 2],
}

impl Photo {
    pub(crate) fn new(a: &FaceImage) -> Option<Self> {
        let source = a.picture.as_ref()?;
        let (w, h) = source.size();
        if w == 0 || h == 0 {
            return None;
        }
        let alpha = (255.0 * a.opacity).round() as u8;
        if alpha == 0 {
            return None;
        }
        let inverse = fit(&a.controls).ok()?;
        let (w, h) = (w as f64, h as f64);
        let quad = [inverse.uv(P2(0.0, 0.0))?, inverse.uv(P2(w, 0.0))?, inverse.uv(P2(w, h))?, inverse.uv(P2(0.0, h))?];
        Some(Self { source: source.clone(), inverse, alpha, quad, bounds: bounds(quad.into_iter()) })
    }

    pub(crate) fn sample(&self, uv: P2, period: Option<f64>) -> Option<[u8; 3]> {
        // For a photo across a round host's seam the corresponding source pixel may
        // live one or more turns away from this station on the developed chart.
        let [lo, hi] = self.bounds;
        if uv.1 < lo.1 || uv.1 > hi.1 {
            return None;
        }
        let (w, h, rgb) = self.source.pixels();
        let sample = |uv: P2| {
            let pixel = self.inverse.pixel(uv)?;
            if !(pixel.0 >= 0.0 && pixel.0 < w as f64 && pixel.1 >= 0.0 && pixel.1 < h as f64) {
                return None;
            }
            // Image coordinates are measured from the top left corner, so each
            // source texel's centre lies a half pixel in from its integer boundary.
            let (x, y) = (pixel.0 - 0.5, pixel.1 - 0.5);
            let texel = |x: f64, y: f64| {
                let (i, j) = (x.clamp(0.0, (w - 1) as f64) as usize, y.clamp(0.0, (h - 1) as f64) as usize);
                rgb.get((j * w + i) * 3..)?.first_chunk::<3>()
            };
            let (col, row) = (x.floor(), y.floor());
            let (u, v) = (x - col, y - row);
            let (a, b, c, d) = (texel(col, row)?, texel(col + 1.0, row)?, texel(col, row + 1.0)?, texel(col + 1.0, row + 1.0)?);
            let lerp = |a: u8, b: u8| f64::from(a) * (1.0 - u) + f64::from(b) * u;
            Some(std::array::from_fn(|i| (lerp(a[i], b[i]) * (1.0 - v) + lerp(c[i], d[i]) * v).round() as u8))
        };
        match period {
            Some(p) => {
                let first = ((lo.0 - uv.0) / p).ceil() as i64;
                let last = ((hi.0 - uv.0) / p).floor() as i64;
                (first..=last.min(first.saturating_add(64))).find_map(|turn| sample(P2(uv.0 + p * turn as f64, uv.1)))
            }
            None if lo.0 <= uv.0 && uv.0 <= hi.0 => sample(uv),
            None => None,
        }
    }

    pub(crate) fn over(&self, rgb: [u8; 3], under: [u8; 4]) -> [u8; 4] {
        let a = u32::from(self.alpha);
        let blend = |src: u8, dst: u8| ((u32::from(src) * a + u32::from(dst) * (255 - a) + 127) / 255) as u8;
        [blend(rgb[0], under[0]), blend(rgb[1], under[1]), blend(rgb[2], under[2]), blend(255, under[3])]
    }
}

/// Integer bounds of what a photo can occupy in the view and one premultiplied RGBA tile within them.
pub(crate) fn image(at: (usize, usize), (w, h): (usize, usize), rgba: Vec<u8>) -> Prim {
    Prim::Image { at: (at.0 as f32, at.1 as f32), width: w as u32, height: h as u32, rgba, ink: false, angle: 0.0 }
}

pub(crate) fn pixel_bounds(view: &View, pts: impl Iterator<Item = P2>) -> Option<[(usize, usize); 2]> {
    let [a, b] = bounds(pts);
    let lo = (a.0.floor().max(0.0), a.1.floor().max(0.0));
    let hi = (b.0.ceil().min(f64::from(view.width)), b.1.ceil().min(f64::from(view.height)));
    (hi.0 > lo.0 && hi.1 > lo.1).then_some([(lo.0 as usize, lo.1 as usize), (hi.0 as usize, hi.1 as usize)])
}

pub(super) fn unrolled(
    d: &mut Drawing,
    m: &Model,
    chart: &Chart,
    clip: &PatchClip<'_>,
    skip: Option<Id>,
    station_scale: f64,
    project: impl Fn(P2) -> P2,
) -> bool {
    if m.elements.id(chart.element) == skip {
        return false;
    }
    let mut incomplete = false;
    let mut budget = super::MAX_IMAGE_FILL;
    for id in m.rare("faceimage") {
        let Some(Element::FaceImage(a)) = m.elements.get(id) else { continue };
        if Some(id) == skip || a.host != chart.element || a.face != chart.face {
            continue;
        }
        let Some(photo) = Photo::new(a) else { continue };
        let [a, b, c, e] = photo.quad.map(|p| P2(p.0 * station_scale, p.1));
        let patch = clip.triangles([[a, b, c], [a, c, e]].into_iter());
        incomplete |= patch.incomplete;
        let px = |q| {
            let (x, y) = d.view.px(project(q));
            P2(f64::from(x), f64::from(y))
        };
        let Some([lo, hi]) = pixel_bounds(&d.view, patch.triangles.iter().flatten().copied().map(px)) else { continue };
        let (w, h) = (hi.0 - lo.0, hi.1 - lo.1);
        let n = w.saturating_mul(h);
        if n > budget {
            incomplete = true;
            continue;
        }
        budget -= n;
        let mut rgba = vec![0; n * 4];
        let mut work = super::MAX_IMAGE_FILL * 4;
        for tri in patch.triangles {
            let vertices = tri.map(px);
            let Some([from, to]) = pixel_bounds(&d.view, vertices.into_iter()) else { continue };
            let [a, b, c] = vertices;
            let (u, v) = (b - a, c - a);
            let det = u.cross(v);
            if det.abs() < 1e-8 {
                continue;
            }
            let cost = (to.0 - from.0).saturating_mul(to.1 - from.1);
            if cost > work {
                incomplete = true;
                break;
            }
            work -= cost;
            for y in from.1..to.1 {
                for x in from.0..to.0 {
                    let p = P2(x as f64 + 0.5, y as f64 + 0.5) - a;
                    let (u, v) = (p.cross(v) / det, u.cross(p) / det);
                    if u < -1e-9 || v < -1e-9 || u + v > 1.0 + 1e-9 {
                        continue;
                    }
                    let face = tri[0] + (tri[1] - tri[0]) * u + (tri[2] - tri[0]) * v;
                    if let Some(rgb) = photo.sample(P2(face.0 / station_scale, face.1), chart.period().map(|p| p / station_scale)) {
                        let k = ((y - lo.1) * w + x - lo.0) * 4;
                        rgba[k..k + 4].copy_from_slice(&photo.over(rgb, [0; 4]));
                    }
                }
            }
        }
        d.own(Some(id));
        d.part(Part::Projection);
        d.push(image(lo, (w, h), rgba));
    }
    d.own(None);
    incomplete
}
