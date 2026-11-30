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
                (hi > lo).then_some(if lo <= sill && sill < hi { sill } else { (lo + hi) * 0.5 })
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
        let slices: Vec<_> = voids.iter().flat_map(|mesh| view3d::level_slice(mesh, cut)).collect();
        let mut rings = Vec::new();
        let mut face_strips = Vec::new();
        let mut jambs = Vec::new();
        if slices.is_empty() {
            return Self { rings, face_strips, jambs };
        }

        // These are the same chords the plan draws on a curved wall. Every span encloses a convex
        // quadrilateral, so the cut and the face strokes use the same straight clipping boundaries.
        let length = axis.length();
        let outer = axis.points(0.0, length, ext);
        let inner = axis.points(0.0, length, int);
        let boundary: Vec<_> = inner.iter().chain(outer.iter().rev()).copied().collect();
        let regions: Vec<_> = slices.iter().map(Vec::as_slice).collect();
        for (i, o) in inner.windows(2).zip(outer.windows(2)) {
            let span = [i[0], i[1], o[1], o[0]];
            for slice in &slices {
                let mut inside = slice.clone();
                for (a, b) in geom::ring_edges(&span) {
                    inside = geom::clip(&inside, |p| (b - a).cross(p - a));
                    if inside.is_empty() {
                        break;
                    }
                }
                if inside.len() >= 3 && geom::area(&inside).abs() > 1e-6 {
                    rings.push(inside);
                }
            }
            for (a, b) in [(i[0], i[1]), (o[1], o[0])] {
                let inward = (b - a).unit().perp();
                let probe = inward * 1e-6;
                for (p, q, inside) in edge_pieces(a, b, &regions, probe) {
                    if inside.is_some() {
                        face_strips.push(vec![p + probe, q + probe, q - inward * past, p - inward * past]);
                    }
                }
            }
        }
        // Only the cutter's own boundary can make a jamb. The chords dividing the wall into
        // spans and boundaries between overlapping cutter regions never get a line.
        for (index, slice) in slices.iter().enumerate() {
            let others: Vec<_> = regions.iter().enumerate().filter_map(|(k, r)| (k != index).then_some(*r)).collect();
            let outward = if geom::area(slice) > 0.0 { -1.0 } else { 1.0 };
            for (a, b) in geom::ring_edges(slice).filter(|(a, b)| a.dist(*b) > 1e-6) {
                let probe = (b - a).unit().perp() * (outward * 1e-4);
                for (p, q, inside_wall) in edge_pieces(a, b, &[&boundary], probe) {
                    if inside_wall.is_some() {
                        jambs.extend(
                            edge_pieces(p, q, &others, probe).into_iter().filter_map(|(u, v, inside)| inside.is_none().then_some((u, v))),
                        );
                    }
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
