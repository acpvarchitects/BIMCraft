//! The portion of a wall opened by a hosted family's voids at the plan cut.

use super::*;

pub(super) struct OpeningCut {
    pub hole: walls::Hole,
    /// A shaped opening can have an empty slice, for example between two separate parts of its mesh.
    pub shaped: Option<WallCut>,
}

impl OpeningCut {
    pub fn at(m: &Model, e: &Element, w: &Wall, cut: f64, past: f64) -> Option<Self> {
        let voids = m.opening_voids(e);
        Self::at_with_voids(m, e, w, cut, past, &voids)
    }

    /// The placement tool shows the unit at its sill when the cutter reaches it. Otherwise choose a
    /// section through a real cutter triangle so even disjoint height bands have a visible preview.
    pub fn preview(m: &Model, e: &Element, w: &Wall, sill: f64, past: f64) -> Option<(f64, Self)> {
        let voids = m.opening_voids(e);
        let cut = voids
            .iter()
            .flatten()
            .filter_map(|tri| {
                let [a, b, c] = tri.map(|p| p[2]);
                let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
                (hi > lo).then(|| if lo <= sill && sill < hi { sill } else { (lo + hi) * 0.5 })
            })
            .min_by(|a, b| (a - sill).abs().total_cmp(&(b - sill).abs()))
            .unwrap_or(sill);
        Some((cut, Self::at_with_voids(m, e, w, cut, past, &voids)?))
    }

    fn at_with_voids(m: &Model, e: &Element, w: &Wall, cut: f64, past: f64, voids: &[Vec<[view3d::P3; 3]>]) -> Option<Self> {
        let hole = m.opening_hole_with_voids(e, cut, voids)?;
        let shaped = (!voids.is_empty()).then(|| WallCut::new(&Axis::of(w), walls::faces(m, w), past, voids, cut));
        Some(Self { hole, shaped })
    }
}

pub(super) struct WallCut {
    /// Where the wall is cleared. The same regions tell the Family Editor which solids beneath the cut it can pick.
    pub rings: Vec<Vec<P2>>,
    /// Narrow strips across each face where it meets a void. They interrupt the wall's own outline
    /// before it gets its pen, so a wide pen leaves no ink outside the face in the opening.
    pub face_strips: Vec<Vec<P2>>,
    jambs: Vec<(P2, P2)>,
}

impl WallCut {
    pub fn new(axis: &Axis, (ext, int): (f64, f64), past: f64, voids: &[Vec<[view3d::P3; 3]>], cut: f64) -> Self {
        let off = |q: P2| axis.project(q).1;
        let rings: Vec<_> = voids
            .iter()
            .flat_map(|v| view3d::level_slice(v, cut))
            .map(|r| geom::clip(&geom::clip(&r, |q| ext - off(q)), |q| off(q) - int))
            .filter(|r| r.len() >= 3 && geom::area(r).abs() > 1e-6)
            .collect();
        let mut face_strips = Vec::new();
        let mut jambs = Vec::new();
        for (i, r) in rings.iter().enumerate() {
            let others: Vec<_> = rings.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, ring)| ring.as_slice()).collect();
            let outward = if geom::area(r) > 0.0 { -1.0 } else { 1.0 };
            for (a, b) in geom::ring_edges(r).filter(|(a, b)| a.dist(*b) > 1e-6) {
                if let Some(face) = [ext, int].into_iter().find(|face| (off(a) - face).abs() < 1e-6 && (off(b) - face).abs() < 1e-6) {
                    let (s, t) = (axis.project(a).0, axis.project(b).0);
                    let stations = axis.stations(s, t);
                    // The mask extends out of the wall and just inside the face for the polyline clip.
                    let (lo, hi) = if face == ext { (face - 1e-6, face + past) } else { (face - past, face + 1e-6) };
                    for span in stations.windows(2) {
                        let (p, q) = (span[0], span[1]);
                        face_strips.push(vec![axis.at(p, lo), axis.at(q, lo), axis.at(q, hi), axis.at(p, hi)]);
                    }
                } else if others.is_empty() {
                    jambs.push((a, b));
                } else {
                    let probe = (b - a).unit().perp() * (outward * 1e-4);
                    jambs.extend(
                        edge_pieces(a, b, &others, probe).into_iter().filter_map(|(p, q, inside)| inside.is_none().then_some((p, q))),
                    );
                }
            }
        }
        Self { rings, face_strips, jambs }
    }

    pub fn draw(&self, d: &mut Drawing) {
        // A level slice is already split into regions without holes. Separate fills keep the overlap of two cutters
        // inside the opening for both the rasterizer and the picker's even-odd rule.
        for region in self.rings.iter().chain(&self.face_strips) {
            d.fill(std::slice::from_ref(region), PAPER);
        }
        for &(a, b) in &self.jambs {
            d.line(&[a, b], Pen::HEAVY, INK, false);
        }
    }
}
