//! What of a survey area a section or an elevation sees: its rings as the view cuts them ([`Model::survey_in_section`]), less
//! what stands in front of its face. Whatever hides the face hides the area, as it hides the face's own lines: another wall,
//! a column, a floor's edge, a family, the part past the line of an element the line cuts, and the host itself where its
//! face turns away. What lies behind the face, or beside it, hides nothing of it.
//!
//! What hides is the triangles the view's hidden-line picture draws opaque ([`crate::render`] gathers them), in space. Each
//! is cut at the line, as the picture cuts it; the part of it nearer than the face (by more than a hair, measured along the
//! face's normal) is taken out of the area's fill, piece by piece of the face on one plane, and its outline, edge by edge.
//! Both are exact for planes: a curved face is followed in chords [`super::STEP`] mm long, as the area is drawn.

use super::{SurveyArea, pieces_on, section_rings, within};
use crate::face::{Chart, Surface};
use crate::geom::{self, P2};
use crate::model::{Id, Model, Section};
use crate::view3d::P3;

/// How much nearer than a face something must be to hide it, mm along the face's normal: a hair, so what stands against
/// the face (a column's back, a wall's end butting it) doesn't.
const FRONT: f64 = 1.0;

/// The same for the host's own triangles, mm: more than its curved face's chords stray from the chords an area follows.
const OWN: f64 = 10.0;

/// How square to the view a face's piece is counted, at the least, as a tolerance along the view is worked out: a piece
/// turned further is nearly edge on, and covers next to nothing.
const SQUARE: f64 = 0.2;

/// Survey area `a` as a section or an elevation sees it past what hides it, in the view's own millimetres: what to fill
/// (by the non-zero rule) and the parts of its outline to stroke, each with whether it is a closed ring.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub fill: Vec<Vec<P2>>,
    pub lines: Vec<(Vec<P2>, bool)>,
}

/// A section's or an elevation's frame: its line's start, the way the line runs and the way it looks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    start: P2,
    u: P2,
    looking: P2,
}

impl Frame {
    pub(crate) fn of(v: &Section) -> Frame {
        Frame { start: v.start, u: (v.end - v.start).unit(), looking: v.looking() }
    }

    /// Depth gap that hides a mark on a face with this unit normal. Chords on the same curved
    /// host can differ by more than those of two unrelated faces. Project that margin along the view.
    pub(crate) fn occlusion_gap(&self, normal: P3, own: bool) -> f64 {
        let margin = if own { OWN } else { FRONT };
        margin / dot(normal, self.looking3()).abs().max(SQUARE)
    }

    /// How far past the line point `p` lies.
    pub(crate) fn past(&self, p: P3) -> f64 {
        (P2(p[0], p[1]) - self.start).dot(self.looking)
    }

    /// Where the view sees `p`: along its line from its start, and up.
    pub(crate) fn seen(&self, p: P3) -> P2 {
        P2((P2(p[0], p[1]) - self.start).dot(self.u), p[2])
    }

    /// The way the view looks, in space.
    fn looking3(&self) -> P3 {
        [self.looking.0, self.looking.1, 0.0]
    }

    /// How far past the line the plane through `origin` square to `normal` lies where the view sees `q`.
    fn depth(&self, (origin, normal): (P3, P3), q: P2) -> f64 {
        let at = self.start + self.u * q.0;
        let base = [at.0, at.1, q.1];
        dot(normal, sub(origin, base)) / dot(normal, self.looking3())
    }

    /// `ring` in space cut to what lies past the line, short of `far` and inside `crop` (the line's length, and the crop's
    /// bottom and top).
    pub(crate) fn kept(&self, ring: Vec<P3>, far: Option<f64>, crop: Option<(f64, [f64; 2])>) -> Vec<P3> {
        let mut kept = clip3(&ring, |p| self.past(p));
        if let Some(far) = far {
            kept = clip3(&kept, |p| far - self.past(p));
        }
        if let Some((len, [bottom, top])) = crop {
            kept = clip3(&kept, |p| self.seen(p).0);
            kept = clip3(&kept, |p| len - self.seen(p).0);
            kept = clip3(&kept, |p| p[2] - bottom);
            kept = clip3(&kept, |p| top - p[2]);
        }
        kept
    }
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The part of the ring `ring` in space where `f` is 0 or more: a plane's side, `f` linear.
fn clip3(ring: &[P3], f: impl Fn(P3) -> f64) -> Vec<P3> {
    let mut out = Vec::with_capacity(ring.len() + 2);
    for k in 0..ring.len() {
        let (p, q) = (ring[k], ring[(k + 1) % ring.len()]);
        let (fp, fq) = (f(p), f(q));
        if fp >= 0.0 {
            out.push(p);
        }
        if (fp >= 0.0) != (fq >= 0.0) {
            let t = fp / (fp - fq);
            out.push(std::array::from_fn(|i| p[i] + (q[i] - p[i]) * t));
        }
    }
    out
}

/// The normal of the flat ring `ring` (Newell's), its length twice the ring's area.
fn newell(ring: &[P3]) -> P3 {
    let mut n = [0.0; 3];
    for k in 0..ring.len() {
        let (p, q) = (ring[k], ring[(k + 1) % ring.len()]);
        n[0] += (p[1] - q[1]) * (p[2] + q[2]);
        n[1] += (p[2] - q[2]) * (p[0] + q[0]);
        n[2] += (p[0] - q[0]) * (p[1] + q[1]);
    }
    n
}

/// The box round `pts`.
fn bounds(pts: &[P2]) -> [P2; 2] {
    pts.iter().fold([P2(f64::INFINITY, f64::INFINITY), P2(f64::NEG_INFINITY, f64::NEG_INFINITY)], |[lo, hi], q| {
        [P2(lo.0.min(q.0), lo.1.min(q.1)), P2(hi.0.max(q.0), hi.1.max(q.1))]
    })
}

fn overlap([a, b]: [P2; 2], [c, d]: [P2; 2]) -> bool {
    a.0 <= d.0 && c.0 <= b.0 && a.1 <= d.1 && c.1 <= b.1
}

/// What may hide an area: a triangle the picture draws, cut at the line, in space; its plane; its edges as the view sees
/// them, the inside to their left; its box on the screen; and how much nearer than a face it must be to hide it.
struct Cover {
    space: Vec<P3>,
    plane: (P3, P3),
    edges: Vec<(P2, P2)>,
    on_screen: [P2; 2],
    own: bool,
}

/// The part, from 0 to 1, of the segment from `a` to `b` inside the convex ring whose edges are `edges` (each with the
/// inside to its left), if any. Two ends within `tol` of the same edge are on its boundary.
pub(crate) fn inside(a: P2, b: P2, edges: &[(P2, P2)], tol: f64) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let d = b - a;
    for &(e, f) in edges {
        let side = f - e;
        let at = side.cross(a - e);
        let rate = side.cross(d);
        if tol > 0.0 && at.abs().max((at + rate).abs()) <= tol * e.dist(f) {
            continue;
        }
        if rate.abs() < 1e-12 {
            if at < 0.0 {
                return None;
            }
        } else {
            let t = -at / rate;
            if rate > 0.0 { t0 = t0.max(t) } else { t1 = t1.min(t) }
        }
        if t0 >= t1 {
            return None;
        }
    }
    Some((t0, t1))
}

/// The convex pieces of area `a`'s outline less its holes and what openings take out, in `(u, v)`, as triangles each on one
/// plane of its face: a faceted face's cut at its facets.
fn flat_triangles(a: &SurveyArea, chart: &Chart) -> Vec<[P2; 3]> {
    let mut pieces = pieces_on(a, chart, false);
    if let (Surface::FacetedSide { facets, .. }, Some(index)) = (&chart.surface, &chart.facet_index) {
        pieces = pieces
            .iter()
            .flat_map(|p| {
                index.overlapping_ring(p).into_iter().filter_map(|i| facets.get(i)).map(|(f, _)| within(p, f)).collect::<Vec<_>>()
            })
            .filter(|p| p.len() >= 3 && geom::area(p).abs() > 1e-6)
            .collect();
    }
    pieces.iter().flat_map(|p| (1..p.len().saturating_sub(1)).map(|k| [p[0], p[k], p[k + 1]])).collect()
}

impl Model {
    /// Open paths share the same projected foreground as the other strokes in this view.
    pub(crate) fn crack_seen(&self, a: &SurveyArea, v: &Section, covers: &[crate::render::face_linework::Cover]) -> Option<Seen> {
        let chart = self.face_chart(a.host, a.face)?;
        let paths = crate::render::face_linework::crack_lines(&chart, &a.outline, v, self.elements.id(a.host), covers);
        (!paths.is_empty()).then(|| Seen { fill: Vec::new(), lines: paths.into_iter().map(|line| (line, false)).collect() })
    }

    /// Survey area `a` as section or elevation `v` sees it past what `hiding` puts in front of it ([`Seen`]): each of
    /// `hiding` a triangle its picture draws opaque, in space, and its element. None where the view doesn't see its face at
    /// all ([`Model::survey_in_section`] gives none); nothing to fill or stroke where all it sees of it is hidden. Where
    /// nothing hides any of it, its rings as they are.
    pub fn survey_seen(&self, a: &SurveyArea, v: &Section, hiding: &[(Id, [P3; 3])]) -> Option<Seen> {
        if matches!(a.kind, super::SurveyKind::Crack(_)) {
            let covers = crate::render::face_linework::covers(&Frame::of(v), hiding);
            return self.crack_seen(a, v, &covers);
        }
        let chart = self.face_chart(a.host, a.face)?;
        let rings = section_rings(a, &chart, v);
        if rings.is_empty() {
            return None;
        }
        let frame = Frame::of(v);
        let flat: Vec<Vec<P2>> = rings.iter().map(|r| r.iter().map(|p| frame.seen(*p)).collect()).collect();
        let whole = bounds(&flat.iter().flatten().copied().collect::<Vec<_>>());
        let host = self.elements.id(a.host);
        let look = frame.looking3();
        // What may hide it: what stands, past the line, where it is on the screen and not flat to the view.
        let covers: Vec<Cover> = hiding
            .iter()
            .filter_map(|(owner, t)| {
                let space = clip3(t, |p| frame.past(p));
                if space.len() < 3 {
                    return None;
                }
                let seen: Vec<P2> = space.iter().map(|p| frame.seen(*p)).collect();
                let on_screen = bounds(&seen);
                let normal = newell(&space);
                let size = dot(normal, normal).sqrt();
                if !overlap(on_screen, whole) || size < 1e-9 || (dot(normal, look) / size).abs() < 1e-6 {
                    return None;
                }
                let ccw = geom::area(&seen) >= 0.0;
                let edges =
                    geom::ring_edges(&seen).filter(|(e, f)| e.dist(*f) > 1e-9).map(|(e, f)| if ccw { (e, f) } else { (f, e) }).collect();
                Some(Cover { plane: (space[0], normal), space, edges, on_screen, own: Some(*owner) == host })
            })
            .collect();
        if covers.is_empty() {
            return Some(Seen { lines: flat.iter().map(|r| (r.clone(), true)).collect(), fill: flat });
        }
        let far = v.depth;
        let crop = v.crop.map(|c| (v.start.dist(v.end), c));
        // The fill: each flat piece of the face as the view sees it, less the part of each cover nearer than its plane.
        let mut fill: Vec<Vec<P2>> = Vec::new();
        let mut hidden_any = false;
        for tri in flat_triangles(a, &chart) {
            let v = (tri[0].1 + tri[1].1 + tri[2].1) / 3.0;
            let piece = frame.kept(tri.iter().map(|q| chart.patch_point(*q, v)).collect(), far, crop);
            if piece.len() < 3 {
                continue;
            }
            let normal = newell(&piece);
            let size = dot(normal, normal).sqrt();
            if size < 1e-9 || (dot(normal, look) / size).abs() < 1e-6 {
                continue;
            }
            let unit_normal = normal.map(|c| c / size);
            let plane = (piece[0], normal);
            let seen: Vec<P2> = piece.iter().map(|p| frame.seen(*p)).collect();
            let before = geom::area(&seen).abs();
            let mut parts = vec![seen];
            let around_piece = bounds(&parts[0]);
            for c in covers.iter().filter(|c| overlap(c.on_screen, around_piece)) {
                let tol = frame.occlusion_gap(unit_normal, c.own);
                let nearer = clip3(&c.space, |p| frame.depth(plane, frame.seen(p)) - frame.past(p) - tol);
                if nearer.len() < 3 {
                    continue;
                }
                let hole: Vec<P2> = nearer.iter().map(|p| frame.seen(*p)).collect();
                if geom::area(&hole).abs() < 1e-6 {
                    continue;
                }
                let around = bounds(&hole);
                parts = parts
                    .into_iter()
                    .flat_map(|p| if overlap(bounds(&p), around) { geom::subtract_convex(&p, &hole) } else { vec![p] })
                    .collect();
                if parts.is_empty() {
                    break;
                }
            }
            hidden_any |= before - parts.iter().map(|p| geom::area(p).abs()).sum::<f64>() > 1e-3;
            // Wound as an outline is: clockwise in the view's mm, so counter-clockwise on screen.
            fill.extend(
                parts
                    .into_iter()
                    .filter(|p| p.len() >= 3 && geom::area(p).abs() > 1e-6)
                    .map(|p| if geom::area(&p) < 0.0 { p } else { p.into_iter().rev().collect() }),
            );
        }
        // The outline: what of each edge no cover hides, joined where it runs on.
        let mut lines: Vec<(Vec<P2>, bool)> = Vec::new();
        for (ring, flat_ring) in rings.iter().zip(&flat) {
            let n = ring.len();
            let mut runs: Vec<Vec<P2>> = Vec::new();
            let (mut whole_ring, mut running, mut first_open) = (true, false, false);
            for k in 0..n {
                let (p, q) = (ring[k], ring[(k + 1) % n]);
                let (ps, qs) = (frame.seen(p), frame.seen(q));
                let mid: P3 = std::array::from_fn(|i| (p[i] + q[i]) / 2.0);
                let face = chart.normal(chart.uv(mid));
                let span = bounds(&[ps, qs]);
                let mut hidden: Vec<(f64, f64)> = Vec::new();
                for c in covers.iter().filter(|c| overlap(c.on_screen, span)) {
                    let Some((mut t0, mut t1)) = inside(ps, qs, &c.edges, 0.0) else { continue };
                    let tol = frame.occlusion_gap(face, c.own);
                    // How much nearer the cover is than the edge, less the tolerance: linear along the edge.
                    let g0 = frame.past(p) - frame.depth(c.plane, ps) - tol;
                    let g1 = frame.past(q) - frame.depth(c.plane, qs) - tol;
                    match (g0 > 0.0, g1 > 0.0) {
                        (true, true) => {}
                        (false, false) => continue,
                        (true, false) => t1 = t1.min(g0 / (g0 - g1)),
                        (false, true) => t0 = t0.max(g0 / (g0 - g1)),
                    }
                    if t1 - t0 > 1e-9 {
                        hidden.push((t0, t1));
                    }
                }
                let shown = shown_spans(hidden);
                if shown != [(0.0, 1.0)] {
                    whole_ring = false;
                }
                let at = |t: f64| ps + (qs - ps) * t;
                for &(t0, t1) in &shown {
                    if running && t0 <= 1e-9 {
                        if let Some(r) = runs.last_mut() {
                            r.push(at(t1));
                        }
                    } else {
                        if k == 0 && t0 <= 1e-9 {
                            first_open = true;
                        }
                        runs.push(vec![at(t0), at(t1)]);
                    }
                    running = t1 >= 1.0 - 1e-9;
                }
                if shown.is_empty() {
                    running = false;
                }
            }
            if whole_ring {
                lines.push((flat_ring.clone(), true));
                continue;
            }
            // A run that reaches the ring's end goes on into the one that started at its beginning.
            if running && first_open && runs.len() > 1 {
                let first = runs.remove(0);
                if let Some(last) = runs.last_mut() {
                    last.extend(first.into_iter().skip(1));
                }
            }
            lines.extend(runs.into_iter().map(|r| (r, false)));
        }
        if !hidden_any && lines.iter().all(|(_, closed)| *closed) {
            return Some(Seen { lines, fill: flat });
        }
        Some(Seen { fill, lines })
    }
}

/// What of 0 to 1 the `hidden` spans leave.
fn shown_spans(mut hidden: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    hidden.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut out, mut at) = (Vec::new(), 0.0);
    for (lo, hi) in hidden {
        if lo > at + 1e-9 {
            out.push((at, lo));
        }
        at = f64::max(at, hi);
    }
    if at < 1.0 - 1e-9 {
        out.push((at, 1.0));
    }
    out
}
