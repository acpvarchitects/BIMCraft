//! Divided surfaces, as Revit's Divide Surface: a side face of a mass laid out in a grid of lines, whose crossings (its nodes)
//! adaptive points stand on. A point on a node stands where the node is, its Z square to the face and out of the mass, its X
//! along the face, so a panel modelled lying flat stands on the face; it follows the node when the mass, its levels or the
//! grid change ([`keep`]), and lets go of it, where it stands, when the node or the surface goes. [`repeat`] fills the grid
//! with copies of a component on its nodes (Revit's Repeat).
//!
//! Side face `f` of a mass runs from its footprint's corner `f` to the next, as `wall_by_face` numbers them, up to the twins of
//! those corners in its top outline: the surface ruled between its base edge B0–B1 and its top edge T0–T1,
//! S(u, v) = (1-v)·((1-u)·B0 + u·B1) + v·((1-u)·T0 + u·T1), straight both ways, so a twisted face is divided as the 3D view
//! draws it. Its u lines run up it, counted from its first corner; its v lines run across it, counted from its base; both
//! borders are lines, so `n` by `m` divisions have (n+1)·(m+1) nodes, node (i, j) where u line i crosses v line j.
//!
//! A surface may run across several side faces in a row (`span`), as one: its u lines are laid out along all of them as along
//! one face as wide as they are together, each standing on the face its place falls on, and a node on the edge between two
//! faces stands square to both on average. A mass whose footprint follows a curve with many corners so has a curved surface to
//! divide, as a smooth face of a Revit mass has, and a panel of three nodes along it bends through them. Detail:
//! [adaptive families](../../../../docs/areas/adaptive-families.md#divided-surfaces).

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Not;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::frame::{newell, norm};
use super::{Frame, Placement};
use crate::derived::Lookup;
use crate::engine::Session;
use crate::geom::P2;
use crate::ids::{Changed, Guid, Id};
use crate::model::{Component, Element, MAX_COORD, Mass, Model, TOL};
use crate::view3d::{Camera, P3, add, cross, dot, mul, sub, weighed};

/// The category of a divided surface, as `Element::category` names it.
pub const CATEGORY: &str = "dividedsurface";

/// The divisions a new grid has each way unless it is told otherwise.
pub const DIVISIONS: u32 = 10;

/// The most divisions a grid has each way: lines closer than that are spread to it.
pub const MAX_DIVISIONS: u32 = 200;

/// The most copies one `repeat` makes.
pub const MAX_REPEAT: usize = 4096;

/// How near, px, a triangle a face is drawn in must come on screen to a node for the node's pixel to show it: from a pixel's
/// middle to its corner, and rounding.
const PIXEL: f64 = 1.0;

/// How near, mm, the point a picture shows at a node's pixel must be to where the line of sight through the node meets a plane
/// of its face to be that face: rounding's worth, which grows along a line that meets the plane aslant.
const ON_FACE: f64 = 5.0;

/// A divided surface: a side face of a mass and the grid laid out on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DividedSurface {
    /// The mass whose face it divides.
    pub mass: Guid,
    /// The face: side face `face` runs from the mass's footprint corner `face` to the next, as `wall_by_face` numbers them.
    pub face: usize,
    /// How many side faces in a row it divides as one surface, from `face` on round the mass (the way its footprint runs): 1,
    /// the face alone; as many as the mass has, the whole way round, its first u line and its last then on the same edge.
    #[serde(default = "one", skip_serializing_if = "is_one", deserialize_with = "whole_count")]
    pub span: usize,
    /// Its u lines, along the face from its first corner (Revit's U Grid).
    #[serde(default)]
    pub u: Layout,
    /// Its v lines, up the face from its base (Revit's V Grid).
    #[serde(default)]
    pub v: Layout,
    /// Whether its nodes show, for adaptive points to be placed on (Revit's Nodes, of the surface's representation).
    #[serde(default, skip_serializing_if = "Not::not")]
    pub nodes: bool,
}

/// The distance between the lines of a new grid laid out by distance, mm, unless it is told otherwise.
pub const DISTANCE: f64 = 1000.0;

/// How a grid's lines are laid out one way, as Revit's U Grid and V Grid are: by number or by distance, and the number and
/// the distance it reads. In a command, `{"distance": mm}` alone lays it out by distance.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    /// By `number`, equal divisions; by `distance`, lines that far apart.
    #[serde(default)]
    pub layout: Spacing,
    /// How many equal divisions, 1 to [`MAX_DIVISIONS`].
    #[serde(default = "divisions", deserialize_with = "whole")]
    pub number: u32,
    /// How far apart its lines are, mm, measured across the middle of the face: what is left over is split between its ends.
    #[serde(default = "distance")]
    pub distance: f64,
}

/// What lays a grid's lines out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spacing {
    #[default]
    Number,
    Distance,
}

/// A count as JSON gives it: a whole number, whether it is written as one or with nothing after its point (as a field typed
/// in a window gives it).
fn whole<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let x = f64::deserialize(d)?;
    if x.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&x) {
        Ok(x as u32)
    } else {
        Err(serde::de::Error::custom(format!("{x} is no whole number")))
    }
}

/// A count, as [`whole`] reads one.
fn whole_count<'de, D: serde::Deserializer<'de>>(d: D) -> Result<usize, D::Error> {
    whole(d).and_then(|x| usize::try_from(x).map_err(serde::de::Error::custom))
}

fn divisions() -> u32 {
    DIVISIONS
}

fn one() -> usize {
    1
}

fn is_one(n: &usize) -> bool {
    *n == 1
}

/// How near a node is to the edge between two faces, as a fraction of its face, to be on it.
const SEAM: f64 = 1e-9;

/// The least cosine of the turn between two faces a node on the edge between them stands square to both at: a turn of 45° or
/// less, as between the faces of a footprint that follows a curve with eight corners or more, is between facets of one smooth
/// surface; at a sharper corner, as a box's, a node stands square to its own face.
const SMOOTH: f64 = std::f64::consts::FRAC_1_SQRT_2 - 1e-9;

fn distance() -> f64 {
    DISTANCE
}

impl Default for Layout {
    fn default() -> Self {
        Layout { layout: Spacing::Number, number: DIVISIONS, distance: DISTANCE }
    }
}

impl Layout {
    /// `n` equal divisions.
    pub fn by_number(n: u32) -> Self {
        Layout { layout: Spacing::Number, number: n, ..Layout::default() }
    }

    /// Lines `d` mm apart.
    pub fn by_distance(d: f64) -> Self {
        Layout { layout: Spacing::Distance, distance: d, ..Layout::default() }
    }
}

/// What an adaptive point of a component stands on in the project, and follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "snake_case", deny_unknown_fields)]
pub enum PointHost {
    /// Node (`u`, `v`) of a divided surface: where its u line `u` crosses its v line `v`, both counted from 0.
    Node { surface: Guid, u: u32, v: u32 },
}

impl PointHost {
    /// The divided surface it is on.
    pub fn surface(&self) -> Guid {
        match self {
            PointHost::Node { surface, .. } => *surface,
        }
    }
}

/// A divided surface where its mass puts it: the faces it runs across and where its lines cross them.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    /// The faces it runs across, in order, each by its corners: its base's first corner and second, then their twins at its
    /// top, the second's first; counter-clockwise seen from outside the mass.
    pub faces: Vec<[P3; 4]>,
    /// The mass's faces either side of them: the one before the first and the one after the last (the run's own last and
    /// first when it goes the whole way round). A node on its border stands square to both faces there when they turn gently.
    pub beside: [Option<[P3; 4]>; 2],
    /// Where each face begins along it, as a fraction of the way across the middle of them all: 0 first.
    pub starts: Vec<f64>,
    /// Where its u lines are, as fractions of the way along it from its first corner: 0 first and 1 last.
    pub u: Vec<f64>,
    /// Where its v lines are, as fractions of the way up it from its base: 0 first and 1 last.
    pub v: Vec<f64>,
    /// How many strips the 3D view cuts each of its faces into where the face twists ([`crate::massing::strips`]).
    pub strips: usize,
}

impl Grid {
    /// Divided surface `d` where its mass is now; none when the mass or one of its faces is gone.
    pub fn of(m: &Model, d: &DividedSurface) -> Option<Grid> {
        let Some(Element::Mass(ms)) = m.elements.get(d.mass) else { return None };
        let sides = Sides::of(m, ms)?;
        let n = sides.bottom.len();
        if d.face >= n || d.span == 0 || d.span > n {
            return None;
        }
        let faces = (0..d.span).map(|k| sides.face((d.face + k) % n)).collect::<Option<Vec<_>>>()?;
        let widths: Vec<f64> = faces.iter().map(|c| norm(sub(at(c, 1.0, 0.5), at(c, 0.0, 0.5)))).collect();
        let across: f64 = widths.iter().sum();
        let up = faces.iter().map(|c| norm(sub(at(c, 0.5, 1.0), at(c, 0.5, 0.0)))).sum::<f64>() / faces.len() as f64;
        let mut starts = Vec::with_capacity(faces.len());
        let mut along = 0.0;
        for w in &widths {
            starts.push(if across > 0.0 { along / across } else { 0.0 });
            along += w;
        }
        let beside = [sides.face((d.face + n - 1) % n), sides.face((d.face + d.span) % n)];
        Some(Grid { faces, beside, starts, u: stations(d.u, across), v: stations(d.v, up), strips: crate::massing::strips(n) })
    }

    /// How many nodes it has along it and up it.
    pub fn size(&self) -> (u32, u32) {
        (count(&self.u), count(&self.v))
    }

    /// The face a fraction `u` of the way along it falls on, and how far along that face.
    fn locate(&self, u: f64) -> (usize, f64) {
        let k = self.starts.iter().rposition(|s| *s <= u + SEAM).unwrap_or(0);
        let (start, end) = (self.starts.get(k).copied().unwrap_or(0.0), self.starts.get(k + 1).copied().unwrap_or(1.0));
        (k, if end - start > 0.0 { ((u - start) / (end - start)).clamp(0.0, 1.0) } else { 0.0 })
    }

    /// Where node (`i`, `j`) is.
    pub fn point(&self, i: u32, j: u32) -> Option<P3> {
        let (k, s) = self.locate(*self.u.get(i as usize)?);
        Some(at(self.faces.get(k)?, s, *self.v.get(j as usize)?))
    }

    /// Node (`i`, `j`) as an adaptive point on it stands: there, its Z square to the face and out of the mass, its X along
    /// the face; on the edge between two faces that turn gently ([`SMOOTH`]), square to both on average.
    pub fn node(&self, i: u32, j: u32) -> Option<Frame> {
        let (u, v) = (*self.u.get(i as usize)?, *self.v.get(j as usize)?);
        let (k, s) = self.locate(u);
        let f = frame_at(self.faces.get(k)?, s, v)?;
        let last = self.faces.len() - 1;
        let other = if s < SEAM {
            if k > 0 { self.faces.get(k - 1) } else { self.beside[0].as_ref() }.map(|c| (c, 1.0))
        } else if s > 1.0 - SEAM {
            if k < last { self.faces.get(k + 1) } else { self.beside[1].as_ref() }.map(|c| (c, 0.0))
        } else {
            None
        };
        match other.and_then(|(c, t)| frame_at(c, t, v)) {
            Some(g) if dot(f.z, g.z) >= SMOOTH => Frame::from_z(f.origin, add(f.z, g.z), add(f.x, g.x)).ok().or(Some(f)),
            _ => Some(f),
        }
    }

    /// Its lines: the u lines, each from its base up, then the v lines across it, a piece across each face.
    pub fn lines(&self) -> Vec<[P3; 2]> {
        let ups = self.u.iter().filter_map(|&u| {
            let (k, s) = self.locate(u);
            let c = self.faces.get(k)?;
            Some([at(c, s, 0.0), at(c, s, 1.0)])
        });
        let across = self.v.iter().flat_map(|&v| self.faces.iter().map(move |c| [at(c, 0.0, v), at(c, 1.0, v)]));
        ups.chain(across).collect()
    }

    /// Every node: its u and v numbers and where it is.
    pub fn points(&self) -> Vec<(u32, u32, P3)> {
        let (nu, nv) = self.size();
        (0..nv).flat_map(|j| (0..nu).filter_map(move |i| Some((i, j, self.point(i, j)?)))).collect()
    }

    /// Whether `at`, the point a picture through camera `cam` shows at node (`i`, `j`)'s pixel, is the node's own face as the
    /// 3D view draws it, which hides nothing of the node. A face that twists is drawn in flat strips ([`crate::massing::side`])
    /// that stand off the ruled surface its nodes are on, the more the bigger the face and its turn and the more aslant the
    /// line of sight, and a pick puts the point a pixel shows on the plane of the triangle at the pixel's middle: so the face's
    /// own point is where the line of sight through the node meets the plane of one of its triangles that comes within
    /// [`PIXEL`] of the node on screen, of the strip the line crosses the face in nearest the node or one either side. In
    /// perspective, of a triangle that passes behind the eye, what must come within a pixel is what is left of it once cut
    /// [`NEAR`](crate::view3d::NEAR) in front of the eye, as the processor and the card cut it to draw and pick it. A part of
    /// the face further off that leans out over the node hides it.
    pub fn shows_face(&self, i: u32, j: u32, cam: &Camera, at: P3) -> bool {
        self.face_points(i, j, cam).unwrap_or_default().iter().any(|p| norm(sub(*p, at)) <= ON_FACE)
    }

    /// Where the line of sight through node (`i`, `j`) meets the planes of its face's triangles that a picture through `cam`
    /// may show at the node's pixel ([`Grid::shows_face`]); none where the node is off the picture.
    fn face_points(&self, i: u32, j: u32, cam: &Camera) -> Option<Vec<P3>> {
        let q = self.point(i, j)?;
        let project = cam.projector();
        let (x, y, _) = project.at(q);
        let toward = cam.toward(q);
        let length = norm(toward);
        if !(x.is_finite() && y.is_finite() && length.is_finite() && length > 0.0) {
            return None;
        }
        let along = mul(toward, 1.0 / length);
        let (k, _) = self.locate(*self.u.get(i as usize)?);
        let tris: Vec<[P3; 3]> = drawn_face(*self.faces.get(k)?, self.strips).collect();
        // Two triangles a strip, from the face's base up: the strip the line crosses the face in nearest the node, or where it
        // misses the face, the node's.
        let strips = (tris.len() / 2).max(1);
        let crossed =
            tris.iter().enumerate().filter_map(|(n, t)| Some((n, meets(q, along, t)?))).min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
        let strip = match crossed {
            Some((n, _)) => n / 2,
            None => ((self.v.get(j as usize)? * strips as f64) as usize).min(strips - 1),
        };
        let here = P2(x, y);
        // Whether triangle `t` comes within a pixel of the node on screen as the view draws it: in perspective, the one or two
        // triangles its part in front of the eye makes (`Projector::in_front`, as the processor and the card cut it), none where
        // all of it is behind the eye; in a parallel view, the triangle itself. One that covers no area on screen, which the
        // processor skips, is none.
        let near = |t: &[P3; 3]| {
            let (parts, count) = project.in_front(t);
            parts.iter().take(count).any(|part| {
                let seen = weighed(t, part).map(|p| {
                    let (x, y, _) = project.at(p);
                    P2(x, y)
                });
                let [a, b, c] = seen;
                seen.iter().all(|s| s.is_finite()) && (b - a).cross(c - a).abs() > 1e-12 && off(here, seen) <= PIXEL
            })
        };
        // In perspective, only in front of the eye, which is `length` off.
        let parallel = cam.eye().is_none();
        let points: Vec<P3> = tris
            .iter()
            .enumerate()
            .filter(|&(n, _)| (n / 2).abs_diff(strip) <= 1)
            .filter(|&(_, t)| near(t))
            .filter_map(|(_, t)| plane_meets(q, along, t))
            .filter(|t| parallel || *t < length)
            .map(|t| add(q, mul(along, t)))
            .collect();
        Some(points)
    }
}

/// Face `c`, as [`Grid::faces`] holds it, in the triangles the 3D view draws it in: as [`crate::massing::side`] draws a side of
/// its mass.
fn drawn_face(c: [P3; 4], strips: usize) -> impl Iterator<Item = [P3; 3]> {
    let [b0, b1, t1, t0] = c;
    let plan = |p: P3| P2(p[0], p[1]);
    crate::massing::side((plan(b0), plan(b1)), (plan(t0), plan(t1)), (b0[2], t0[2]), strips)
}

/// How far along unit `d` from `p` the line through them meets triangle `t`, less than 0 behind `p`; none where it misses the
/// triangle or runs along it.
fn meets(p: P3, d: P3, t: &[P3; 3]) -> Option<f64> {
    let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let h = cross(d, e2);
    let det = dot(e1, h);
    if det.is_nan() || det.abs() <= 1e-12 * norm(e1) * norm(e2) {
        return None;
    }
    let s = sub(p, t[0]);
    let r = cross(s, e1);
    let (a, b) = (dot(s, h) / det, dot(d, r) / det);
    // A hair round its edges, so that a line through an edge or a corner meets the triangles there.
    let hair = 1e-9;
    (a >= -hair && b >= -hair && a + b <= 1.0 + hair).then(|| dot(e2, r) / det)
}

/// How far along unit `d` from `p` the line through them meets the plane of triangle `t`, less than 0 behind `p`; none where it
/// runs along the plane.
fn plane_meets(p: P3, d: P3, t: &[P3; 3]) -> Option<f64> {
    let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
    let facing = dot(d, n);
    (facing.abs() > 1e-9 * norm(n)).then(|| dot(sub(t[0], p), n) / facing)
}

/// How far, px, point `p` is from triangle `t` on screen: 0 inside it or on it.
fn off(p: P2, t: [P2; 3]) -> f64 {
    let edges = [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])];
    let sides = edges.map(|(a, b)| (b - a).cross(p - a));
    if sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0) {
        return 0.0;
    }
    edges.iter().map(|&(a, b)| crate::geom::dist_to_segment(p, a, b)).fold(f64::INFINITY, f64::min)
}

/// Whether `at`, the point a picture through camera `cam` shows at the pixel of node (`u`, `v`) of divided surface `surface`,
/// is the node's own face as the 3D view draws it ([`Grid::shows_face`]).
pub fn shows_own_face(m: &Model, surface: Id, u: u32, v: u32, cam: &Camera, at: P3) -> bool {
    let Some(Element::DividedSurface(d)) = m.elements.get(surface) else { return false };
    Grid::of(m, d).is_some_and(|g| g.shows_face(u, v, cam, at))
}

/// The nodes shown (of the divided surfaces whose `nodes` are on), for adaptive points to be placed on: each surface's id, the
/// node's u and v numbers and its frame (where it is, its Z out of the face), as a point on it stands.
pub fn shown_nodes(m: &Model) -> Vec<(Id, u32, u32, Frame)> {
    let mut out = Vec::new();
    for id in m.rare(CATEGORY) {
        let Some(Element::DividedSurface(d)) = m.elements.get(id) else { continue };
        if !d.nodes {
            continue;
        }
        let Some(grid) = Grid::of(m, d) else { continue };
        let (nu, nv) = grid.size();
        out.extend((0..nv).flat_map(|j| (0..nu).map(move |i| (i, j))).filter_map(|(i, j)| Some((id, i, j, grid.node(i, j)?))));
    }
    out
}

fn count(stations: &[f64]) -> u32 {
    u32::try_from(stations.len()).unwrap_or(u32::MAX)
}

fn lerp(a: P3, b: P3, t: f64) -> P3 {
    add(a, mul(sub(b, a), t))
}

/// The point a fraction `u` along face `c` and `v` up it.
fn at(c: &[P3; 4], u: f64, v: f64) -> P3 {
    let [b0, b1, t1, t0] = *c;
    lerp(lerp(b0, b1, u), lerp(t0, t1, u), v)
}

/// Where `(u, v)` is on face `c`, its Z the face's normal there (out of the mass), its X along the face.
fn frame_at(c: &[P3; 4], u: f64, v: f64) -> Option<Frame> {
    let [b0, b1, t1, t0] = *c;
    let along = lerp(sub(b1, b0), sub(t1, t0), v);
    let up = lerp(sub(t0, b0), sub(t1, b1), u);
    let origin = at(c, u, v);
    // Where the face narrows to a point, its normal is the whole face's.
    Frame::from_z(origin, cross(along, up), along).or_else(|_| Frame::from_z(origin, newell(c).unwrap_or([0.0; 3]), along)).ok()
}

/// Side face `face` of mass `ms`: its base's corners, at the mass's base, and their twins at its top (see [`Grid::faces`]).
pub fn corners(m: &Model, ms: &Mass, face: usize) -> Option<[P3; 4]> {
    Sides::of(m, ms)?.face(face)
}

/// A mass's side faces: its footprint and its top ring, point for point, and the heights of its base and top, read once for
/// all the faces a grid runs across.
struct Sides {
    bottom: Vec<P2>,
    top: Vec<P2>,
    z0: f64,
    z1: f64,
}

impl Sides {
    fn of(m: &Model, ms: &Mass) -> Option<Sides> {
        let (bottom, top) = (ms.footprint(), ms.top_ring());
        if top.len() != bottom.len() {
            return None;
        }
        let (z0, z1) = m.span(ms.level, ms.base_offset, ms.top_level, ms.height);
        Some(Sides { bottom, top, z0, z1 })
    }

    /// Side face `face`, as [`corners`] gives it.
    fn face(&self, face: usize) -> Option<[P3; 4]> {
        let n = self.bottom.len();
        if face >= n {
            return None;
        }
        let (b0, b1, t0, t1) = (self.bottom[face], self.bottom[(face + 1) % n], self.top[face], self.top[(face + 1) % n]);
        Some([[b0.0, b0.1, self.z0], [b1.0, b1.1, self.z0], [t1.0, t1.1, self.z1], [t0.0, t0.1, self.z1]])
    }
}

/// Where `layout` puts its lines along a side `length` mm long: fractions of the way along, 0 first and 1 last. Lines at a
/// distance are measured out from the middle of what fits whole, the rest split between the two ends; one nearer an end than
/// [`TOL`] is that end's.
pub fn stations(layout: Layout, length: f64) -> Vec<f64> {
    match layout.layout {
        Spacing::Number => {
            let n = layout.number.clamp(1, MAX_DIVISIONS);
            (0..=n).map(|i| f64::from(i) / f64::from(n)).collect()
        }
        Spacing::Distance if length > TOL && layout.distance.is_finite() && layout.distance > 0.0 => {
            let d = layout.distance;
            let d = d.max(length / f64::from(MAX_DIVISIONS - 2));
            let whole = (length / d + 1e-9).floor();
            let rest = (length - whole * d).max(0.0);
            let mut out = vec![0.0];
            let mut k = 0.0;
            while k <= whole {
                let p = rest / 2.0 + k * d;
                if p > TOL && p < length - TOL {
                    out.push(p / length);
                }
                k += 1.0;
            }
            out.push(1.0);
            out
        }
        Spacing::Distance => vec![0.0, 1.0],
    }
}

/// The rules for divided surface `d`: on a side face of a mass, its layouts in range.
pub(crate) fn check(m: &Model, who: &str, d: &DividedSurface) -> Result<(), String> {
    let Some(Element::Mass(ms)) = m.elements.get(d.mass) else {
        return Err(format!("{who}: `mass` must name a mass, the one whose face it divides"));
    };
    let n = ms.boundary.len();
    if d.face >= n {
        return Err(format!(
            "{who}: its mass has {n} side faces, numbered 0 to {}, and no face {}: give `face` one of them",
            n.saturating_sub(1),
            d.face
        ));
    }
    if d.span == 0 || d.span > n {
        return Err(format!("{who}: `span` runs it across {} faces; give 1 to {n}, as many as its mass has", d.span));
    }
    // Once: two grids on a face would give a point two nodes where it looks for one. One whose own face or span is out of range
    // is left out, for its own rule above to name it.
    let lookup = m.lookup();
    let on_face = lookup
        .referrers(&d.mass)
        .filter_map(|id| match m.elements.get(id) {
            Some(Element::DividedSurface(o)) if o.mass == d.mass => Some(o),
            _ => None,
        })
        .filter(|o| o.face < n && (1..=n).contains(&o.span) && overlap(o, d, n))
        .count();
    if on_face > 1 {
        return Err(format!(
            "{who}: face {} of mass {} is divided already: a divided surface goes with its mass (copy the mass), and the one \
             there changes by `modify`",
            d.face,
            m.elements.id(d.mass).unwrap_or_default()
        ));
    }
    for (key, layout) in [("u", d.u), ("v", d.v)] {
        let (k, x) = (layout.number, layout.distance);
        if !(1..=MAX_DIVISIONS).contains(&k) {
            return Err(format!("{who}: `{key}` divides it into {k}; give 1 to {MAX_DIVISIONS} divisions"));
        }
        if !(x.is_finite() && (TOL..=MAX_COORD).contains(&x)) {
            return Err(format!("{who}: `{key}` spaces its lines {x} mm apart; give {TOL} mm or more"));
        }
    }
    Ok(())
}

/// What Divide Surface makes of mass `ms`'s side faces not in `taken` (divided already): its faces in runs, one surface each,
/// as Revit divides a smooth face whole. Faces in a row that turn gently from one to the next ([`SMOOTH`], 45 degrees or less
/// in plan, where a node on the edge between them stands square to both) are one run, so a mass whose footprint follows a
/// curve is one surface round it and a box is four; a run is broken where a face is taken. Each run's faces in order round the
/// mass, for `divide_surface`'s `faces` (with `as_one` when there are more than one).
pub fn smooth_runs(ms: &Mass, taken: &BTreeSet<usize>) -> Vec<Vec<usize>> {
    let ring = ms.footprint();
    let n = ring.len();
    let along = |k: usize| {
        let (a, b) = (ring[k], ring[(k + 1) % n]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = dx.hypot(dy);
        (l > 0.0).then_some((dx / l, dy / l))
    };
    // Whether face k - 1 turns gently into face k, at corner k.
    let gentle: Vec<bool> = (0..n)
        .map(|k| match (along((k + n - 1) % n), along(k)) {
            (Some(a), Some(b)) => n >= 3 && a.0 * b.0 + a.1 * b.1 >= SMOOTH,
            _ => false,
        })
        .collect();
    // From a face that begins a run (after a sharp turn or a face taken), so none is cut where the walk round begins.
    let start = (0..n).find(|k| !gentle[*k] || taken.contains(&((k + n - 1) % n))).unwrap_or(0);
    let mut runs: Vec<Vec<usize>> = Vec::new();
    let mut run: Vec<usize> = Vec::new();
    for i in 0..n {
        let f = (start + i) % n;
        if (taken.contains(&f) || !gentle[f]) && !run.is_empty() {
            runs.push(std::mem::take(&mut run));
        }
        if !taken.contains(&f) {
            run.push(f);
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    runs
}

/// The side faces divided surface `d` runs across, of a mass of `n`.
pub fn covered(d: &DividedSurface, n: usize) -> BTreeSet<usize> {
    let n = n.max(1);
    (0..d.span.min(n)).map(|k| (d.face % n + k) % n).collect()
}

/// Whether divided surfaces `a` and `b` share a face of a mass of `n`: one's run begins on a face of the other's.
fn overlap(a: &DividedSurface, b: &DividedSurface, n: usize) -> bool {
    let n = n.max(1);
    let begins_in = |run: &DividedSurface, face: usize| (face % n + n - run.face % n) % n < run.span.clamp(1, n);
    begins_in(a, b.face) || begins_in(b, a.face)
}

/// The rules for an adaptive component's points on nodes: each on a node a divided surface has.
pub(crate) fn check_hosts(m: &Model, who: &str, p: &Placement) -> Result<(), String> {
    let mut sizes: BTreeMap<Guid, Option<(u32, u32)>> = BTreeMap::new();
    for (&n, h) in &p.hosts {
        let PointHost::Node { surface, u, v } = *h;
        if n == 0 {
            return Err(format!("{who}: its points are numbered from 1"));
        }
        let Some(Element::DividedSurface(d)) = m.elements.get(surface) else {
            return Err(format!("{who}: its point {n} stands on {surface}, which is no divided surface"));
        };
        // Without its mass's face it has no nodes, and its own rule says why.
        let Some((nu, nv)) = *sizes.entry(surface).or_insert_with(|| Grid::of(m, d).map(|g| g.size())) else { continue };
        if u >= nu || v >= nv {
            return Err(format!(
                "{who}: its point {n} stands on node ({u}, {v}) of divided surface {}, whose nodes run from (0, 0) to ({}, {})",
                m.elements.id(surface).unwrap_or_default(),
                nu.saturating_sub(1),
                nv.saturating_sub(1)
            ));
        }
    }
    Ok(())
}

/// Placement `world`, in the project, with each point on a node where the node puts it: the frames of the points on nodes.
pub(crate) fn place(m: &Model, world: &mut Placement) -> Result<(), String> {
    let mut grids: BTreeMap<Guid, Option<Grid>> = BTreeMap::new();
    for (&n, h) in &world.hosts {
        let PointHost::Node { surface, u, v } = *h;
        let Some(Element::DividedSurface(d)) = m.elements.get(surface) else {
            return Err(format!("point {n} is to stand on {surface}, which is no divided surface"));
        };
        let grid = grids
            .entry(surface)
            .or_insert_with(|| Grid::of(m, d))
            .as_ref()
            .ok_or_else(|| format!("point {n}: divided surface {surface} is on no face of a mass"))?;
        let (nu, nv) = grid.size();
        let frame = grid.node(u, v).ok_or_else(|| {
            format!(
                "point {n}: divided surface {surface} has no node ({u}, {v}); its nodes run from (0, 0) to ({}, {})",
                nu.saturating_sub(1),
                nv.saturating_sub(1)
            )
        })?;
        world.frames.insert(n, frame);
    }
    Ok(())
}

fn hosted(c: &Component) -> bool {
    c.adaptive.as_ref().is_some_and(|a| !a.hosts.is_empty())
}

/// After a command: each adaptive point on a node stands on it again where the command moved the node (its mass, the mass's
/// levels, the surface's grid) or the point's component. A point whose node the command took away (a grid of fewer lines, a
/// mass of fewer faces) lets go of it, where it stands; one the command itself put on a node there is none of is left for
/// [`Model::check`] to refuse. Without the command's changes to go by, every divided surface's points.
pub(crate) fn keep(s: &mut Session, before: &Model, verified: bool) {
    let m = &s.model;
    let lookup = m.lookup();
    let surfaces: Vec<Id> = lookup.rare(CATEGORY).collect();
    if surfaces.is_empty() {
        return;
    }
    let mut todo: BTreeSet<Id> = BTreeSet::new();
    let mut moved: BTreeSet<Id> = BTreeSet::new();
    match (verified, m.changed_since(before)) {
        (true, Changed::Ids(ids)) => {
            let (mut masses, mut levels) = (BTreeSet::new(), BTreeSet::new());
            for id in ids {
                match m.elements.get(id) {
                    Some(Element::Component(c)) if hosted(c) => {
                        todo.insert(id);
                    }
                    Some(Element::DividedSurface(_)) => {
                        moved.insert(id);
                    }
                    Some(Element::Mass(_)) => {
                        masses.insert(m.guid(id));
                    }
                    Some(Element::Level(_)) => {
                        levels.insert(m.guid(id));
                    }
                    _ => {}
                }
            }
            // A component stands on its level, which holds its points; a mass between its levels.
            for l in &levels {
                todo.extend(lookup.referrers(l).filter(|r| matches!(m.elements.get(*r), Some(Element::Component(c)) if hosted(c))));
            }
            if !levels.is_empty() {
                for id in lookup.rare("mass") {
                    if let Some(Element::Mass(ms)) = m.elements.get(id)
                        && (levels.contains(&ms.level) || ms.top_level.is_some_and(|t| levels.contains(&t)))
                    {
                        masses.insert(m.guid(id));
                    }
                }
            }
            if !masses.is_empty() {
                moved.extend(
                    surfaces
                        .iter()
                        .copied()
                        .filter(|id| matches!(m.elements.get(*id), Some(Element::DividedSurface(d)) if masses.contains(&d.mass))),
                );
            }
        }
        _ => moved.extend(surfaces.iter().copied()),
    }
    // The components whose nodes moved, as against those that moved themselves.
    let mut followers: BTreeSet<Id> = BTreeSet::new();
    for id in moved {
        let g = m.guid(id);
        followers.extend(lookup.referrers(&g).filter(|r| matches!(m.elements.get(*r), Some(Element::Component(c)) if hosted(c))));
    }
    todo.extend(followers.iter().copied());
    let mut grids: BTreeMap<Guid, Option<Grid>> = BTreeMap::new();
    let mut placed: Vec<(Id, Placement)> = Vec::new();
    for id in todo {
        let Some(Element::Component(c)) = m.elements.get(id) else { continue };
        let Some(placement) = &c.adaptive else { continue };
        let Ok(axes) = m.component_axes(c) else { continue };
        let mut next = placement.clone();
        for (&n, h) in &placement.hosts {
            let PointHost::Node { surface, u, v } = *h;
            let grid = grids.entry(surface).or_insert_with(|| match m.elements.get(surface) {
                Some(Element::DividedSurface(d)) => Grid::of(m, d),
                _ => None,
            });
            match grid.as_ref().and_then(|g| g.node(u, v)).and_then(|f| f.into_local(axes, c.mirrored).ok()) {
                Some(local) => {
                    next.frames.insert(n, local);
                }
                None if followers.contains(&id) => {
                    next.hosts.remove(&n);
                }
                None => {}
            }
        }
        if next != *placement {
            placed.push((id, next));
        }
    }
    if placed.is_empty() {
        return;
    }
    let m = s.model_mut();
    for (id, next) in placed {
        if let Some(Element::Component(c)) = m.elements.get_mut(id) {
            c.adaptive = Some(next);
        }
    }
}

/// Whether element `e` has a point on a node of a divided surface in `gone`.
pub(crate) fn stands_on(e: &Element, gone: &BTreeSet<Guid>) -> bool {
    matches!(e, Element::Component(c) if c.adaptive.as_ref().is_some_and(|a| a.hosts.values().any(|h| gone.contains(&h.surface()))))
}

/// A copy's points stand on no node: put where its original's were, it would stand on them too.
pub(crate) fn detach(e: &mut Element) {
    if let Element::Component(c) = e
        && let Some(a) = &mut c.adaptive
    {
        a.hosts.clear();
    }
}

/// Mass `mass`, of `n` corners, mirrored in place, runs its outline round the other way: a divided surface on its face `f` is
/// on face `n - 2 - f` now, the same face (one across a run of faces begins at what was its last). Its nodes are counted
/// from that face's first corner, so the points on them keep their numbers and face out of the mass as before, along it from
/// the other end.
pub(crate) fn mirrored(m: &mut Model, mass: Guid, n: usize, lookup: &Lookup) {
    let on: Vec<Id> = lookup
        .referrers(&mass)
        .filter(|id| matches!(m.elements.get(*id), Some(Element::DividedSurface(d)) if d.mass == mass && d.face < n))
        .collect();
    for id in on {
        if let Some(Element::DividedSurface(d)) = m.elements.get_mut(id) {
            d.face = mirrored_face(d, n);
        }
    }
}

/// The face divided surface `d` (on a face below `n`) begins at on its mass of `n` corners mirrored: its run's last face, which
/// mirrored is the first.
pub(crate) fn mirrored_face(d: &DividedSurface, n: usize) -> usize {
    let n = n.max(1);
    (2 * n).saturating_sub(1 + d.face.min(n - 1) + d.span.clamp(1, n)) % n
}

/// A layout as a command gives it: by distance when it gives a distance and no number or layout.
fn layout(c: &str, p: &Value, key: &str) -> Result<Layout, String> {
    let v = match p.get(key) {
        None | Some(Value::Null) => return Ok(Layout::default()),
        Some(v) => v,
    };
    let mut l: Layout = serde_json::from_value(v.clone()).map_err(|_| {
        crate::commands::bad(
            c,
            format!(
                "`{key}` is {{\"number\": n}}, n equal divisions, or {{\"distance\": mm}}, lines so far apart (and \"layout\", \
                 number or distance, to say which of the two it goes by); not {v}"
            ),
        )
    })?;
    if v.get("distance").is_some() && v.get("number").is_none() && v.get("layout").is_none() {
        l.layout = Spacing::Distance;
    }
    Ok(l)
}

/// `divide_surface`: a divided surface on each of the side faces of a mass it is given, or on all of them; `as_one`, one
/// across them all, which must follow one another round the mass.
pub(crate) fn divide(s: &mut Session, p: &Value) -> Result<Value, String> {
    use crate::commands::{bad, element_id, only, optional_flag};
    let c = "divide_surface";
    only(c, p, &["mass", "faces", "u", "v", "nodes", "as_one"])?;
    let m = &s.model;
    let mass = element_id(c, m, p.get("mass").ok_or_else(|| bad(c, "`mass`, the mass whose faces it divides, is required"))?)?;
    let Some(Element::Mass(ms)) = m.elements.get(mass) else { return Err(bad(c, format!("{mass} isn't a mass"))) };
    let n = ms.footprint().len();
    let faces: BTreeSet<usize> = match p.get("faces") {
        None | Some(Value::Null) => (0..n).collect(),
        Some(Value::Array(a)) if !a.is_empty() => a
            .iter()
            .map(|v| {
                v.as_u64().and_then(|f| usize::try_from(f).ok()).filter(|f| *f < n).ok_or_else(|| {
                    bad(c, format!("`faces` lists side faces by number, 0 to {}, as `wall_by_face` does: {v} is none", n.saturating_sub(1)))
                })
            })
            .collect::<Result<_, _>>()?,
        Some(v) => return Err(bad(c, format!("`faces` is a list of side faces' numbers, 0 to {}, not {v}", n.saturating_sub(1)))),
    };
    let (u, v) = (layout(c, p, "u")?, layout(c, p, "v")?);
    let nodes = optional_flag(c, p, "nodes")?.unwrap_or(false);
    // Each surface's first face and how many it runs across.
    let runs: Vec<(usize, usize)> = if optional_flag(c, p, "as_one")?.unwrap_or(false) {
        let k = faces.len();
        let start = if k == n { Some(0) } else { faces.iter().copied().find(|f| !faces.contains(&((f + n - 1) % n))) };
        match start {
            Some(f) if (0..k).all(|i| faces.contains(&((f + i) % n))) => vec![(f, k)],
            _ => {
                return Err(bad(
                    c,
                    format!(
                        "`as_one` divides faces that follow one another round the mass as one surface, and {faces:?} don't: give a run, as [2, 3, 4]"
                    ),
                ));
            }
        }
    } else {
        faces.iter().map(|f| (*f, 1)).collect()
    };
    let g = m.guid(mass);
    let lookup = m.lookup();
    for id in lookup.rare(CATEGORY) {
        if let Some(Element::DividedSurface(d)) = m.elements.get(id)
            && d.mass == g
            && let Some(f) = covered(d, n).intersection(&faces).next()
        {
            return Err(bad(c, format!("face {f} of mass {mass} is divided already, by {id}: change that one with `modify`")));
        }
    }
    let model = s.model_mut();
    let ids: Vec<Id> = runs
        .into_iter()
        .map(|(face, span)| model.insert(Element::DividedSurface(DividedSurface { mass: g, face, span, u, v, nodes })))
        .collect();
    Ok(json!({ "ids": ids }))
}

/// `repeat`: copies of an adaptive component whose points all stand on nodes of one divided surface, stepped across its grid.
pub(crate) fn repeat(s: &mut Session, p: &Value) -> Result<Value, String> {
    use crate::commands::{bad, element_id, only};
    let c = "repeat";
    only(c, p, &["id", "step"])?;
    let m = &s.model;
    let id = element_id(c, m, p.get("id").ok_or_else(|| bad(c, "`id`, the adaptive component to repeat, is required"))?)?;
    let Some(Element::Component(source)) = m.elements.get(id) else { return Err(bad(c, format!("{id} isn't a component"))) };
    let Some(placement) = m.adaptive_placement(source) else { return Err(bad(c, format!("{id} isn't of an adaptive family"))) };
    let hosts = &placement.hosts;
    let off: Vec<u32> = placement.frames.keys().filter(|n| !hosts.contains_key(n)).copied().collect();
    let Some(surface) = hosts.values().next().map(PointHost::surface) else {
        return Err(bad(c, format!("{id} stands on no node: place its points on the nodes of a divided surface first")));
    };
    if !off.is_empty() {
        return Err(bad(c, format!("{id}'s points {off:?} stand on no node: all its points must, to be repeated across a grid")));
    }
    if hosts.values().any(|h| h.surface() != surface) {
        return Err(bad(c, format!("{id}'s points stand on more than one divided surface: they must all be on one")));
    }
    let Some(Element::DividedSurface(d)) = m.elements.get(surface) else {
        return Err(bad(c, format!("{id} stands on {surface}, which is no divided surface")));
    };
    let grid = Grid::of(m, d).ok_or_else(|| bad(c, format!("divided surface {surface} is on no face of a mass")))?;
    let (nu, nv) = grid.size();
    let nodes: Vec<(u32, i64, i64)> = hosts
        .iter()
        .map(|(n, h)| {
            let PointHost::Node { u, v, .. } = *h;
            (*n, i64::from(u), i64::from(v))
        })
        .collect();
    let (lo_u, hi_u) = (nodes.iter().map(|x| x.1).min().unwrap_or(0), nodes.iter().map(|x| x.1).max().unwrap_or(0));
    let (lo_v, hi_v) = (nodes.iter().map(|x| x.2).min().unwrap_or(0), nodes.iter().map(|x| x.2).max().unwrap_or(0));
    let step: [i64; 2] = match p.get("step") {
        None | Some(Value::Null) => [(hi_u - lo_u).max(1), (hi_v - lo_v).max(1)],
        Some(v) => match serde_json::from_value::<[u32; 2]>(v.clone()) {
            Ok([su, sv]) if su >= 1 && sv >= 1 && su <= MAX_DIVISIONS && sv <= MAX_DIVISIONS => [i64::from(su), i64::from(sv)],
            _ => return Err(bad(c, format!("`step` is [nodes along, nodes up], each 1 to {MAX_DIVISIONS}, not {v}"))),
        },
    };
    // Every shift that keeps all its points on the grid.
    let (nu, nv) = (i64::from(nu), i64::from(nv));
    let span = |lo: i64, hi: i64, n: i64, step: i64| (-(lo / step), (n - 1 - hi).max(-1).div_euclid(step));
    let ((a0, a1), (b0, b1)) = (span(lo_u, hi_u, nu, step[0]), span(lo_v, hi_v, nv, step[1]));
    // The places taken already: by a component of the same family and type on the same nodes.
    let lookup = m.lookup();
    let taken: BTreeSet<Vec<(u32, u32, u32)>> = lookup
        .referrers(&surface)
        .filter_map(|r| match m.elements.get(r) {
            Some(Element::Component(o)) if o.family == source.family && o.type_name == source.type_name => o.adaptive.as_ref(),
            _ => None,
        })
        .map(|a| {
            a.hosts
                .iter()
                .map(|(n, h)| {
                    let PointHost::Node { u, v, .. } = *h;
                    (*n, u, v)
                })
                .collect()
        })
        .collect();
    let mut shifts = Vec::new();
    let mut skipped = 0usize;
    for b in b0..=b1 {
        for a in a0..=a1 {
            let moved: Vec<(u32, u32, u32)> = nodes
                .iter()
                .filter_map(|&(n, u, v)| Some((n, u32::try_from(u + a * step[0]).ok()?, u32::try_from(v + b * step[1]).ok()?)))
                .collect();
            if moved.len() != nodes.len() || (a, b) == (0, 0) {
                continue;
            }
            if taken.contains(&moved) {
                skipped += 1;
                continue;
            }
            shifts.push(moved);
            if shifts.len() > MAX_REPEAT {
                return Err(bad(c, format!("it would make more than {MAX_REPEAT} copies: give a larger `step`, or divide the face less")));
            }
        }
    }
    let mut copies = Vec::with_capacity(shifts.len());
    for moved in shifts {
        let mut copy = source.clone();
        let mut next = source.adaptive.clone().unwrap_or_default();
        next.bindings.clear();
        next.hosts = moved.iter().map(|&(n, u, v)| (n, PointHost::Node { surface, u, v })).collect();
        let world: BTreeMap<u32, Frame> = moved.iter().filter_map(|&(n, u, v)| Some((n, grid.node(u, v)?))).collect();
        let Some(first) = world.values().next() else { continue };
        copy.at = P2(first.origin[0], first.origin[1]);
        copy.void_cuts.clear();
        let axes = m.component_axes(&copy).map_err(|e| bad(c, e))?;
        next.frames = world
            .into_iter()
            .map(|(n, f)| f.into_local(axes, copy.mirrored).map(|f| (n, f)))
            .collect::<Result<_, String>>()
            .map_err(|e| bad(c, e))?;
        copy.adaptive = Some(next);
        copies.push(copy);
    }
    let model = s.model_mut();
    let ids: Vec<Id> = copies.into_iter().map(|copy| model.insert(Element::Component(copy))).collect();
    Ok(json!({"ids": ids, "skipped": skipped, "step": step}))
}
