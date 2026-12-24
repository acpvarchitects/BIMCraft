//! A wall's two side faces can have independent batter profiles or surfaces interpolated from surveyed points.
//! Displacement is measured out from the nominal face at a station along the axis and a height above base.
//! The designated variable layer absorbs the change while the other layers retain their thickness. The wall's
//! prisms, caps and openings deform together, and attached ends slide along their joins.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use super::{Axis, Plane};
use crate::geom::{self, P2};
use crate::model::{Function, Id, Layer, MAX_COORD, Model, Shape, Wall};

#[cfg(test)]
pub(crate) use super::shape_points::fields_made;
use super::shape_points::{EPS, PointField};
pub(crate) use super::shape_points::{FacetIndex, covering_plane, facet_breaks, facet_plane};
pub use super::shape_points::{
    checked_face_offsets, face_offset_at, face_offsets, face_outline, face_point, face_point_with_offset, face_triangles, face_uv,
    points_error,
};

/// The most points a face's profile may list.
pub const MAX_PROFILE: usize = 64;
/// The steepest batter, degrees from plumb either way.
pub const MAX_BATTER: f64 = 80.0;

/// A wall's two faces' shapes: none unless given, and a file holds none unless one is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WallShape {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exterior: Option<FaceShape>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interior: Option<FaceShape>,
}

impl WallShape {
    pub fn is_empty(&self) -> bool {
        self.exterior.is_none() && self.interior.is_none()
    }

    pub fn has_points(&self) -> bool {
        [&self.exterior, &self.interior].into_iter().flatten().any(|f| f.points().is_some())
    }

    pub fn face(&self, face: Face) -> &Option<FaceShape> {
        match face {
            Face::Exterior => &self.exterior,
            Face::Interior => &self.interior,
        }
    }

    pub fn face_mut(&mut self, face: Face) -> &mut Option<FaceShape> {
        match face {
            Face::Exterior => &mut self.exterior,
            Face::Interior => &mut self.interior,
        }
    }
}

/// One of a wall's two faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    Exterior,
    Interior,
}

impl Face {
    pub fn name(self) -> &'static str {
        match self {
            Face::Exterior => "exterior",
            Face::Interior => "interior",
        }
    }
}

/// How a face departs from plumb.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FaceShape {
    Batter(Batter),
    /// Points and split lines in (station, height above base), with each point's `z` measured outward.
    Points(Shape),
    /// Smooth interpolation of the same controls, with split lines kept as creases.
    Smooth(Shape),
}

impl FaceShape {
    pub fn from_points(shape: Shape, smooth: bool) -> Self {
        if smooth { Self::Smooth(shape) } else { Self::Points(shape) }
    }

    pub fn points(&self) -> Option<&Shape> {
        match self {
            Self::Points(shape) | Self::Smooth(shape) => Some(shape),
            Self::Batter(_) => None,
        }
    }

    pub fn points_mut(&mut self) -> Option<&mut Shape> {
        match self {
            Self::Points(shape) | Self::Smooth(shape) => Some(shape),
            Self::Batter(_) => None,
        }
    }

    pub fn is_smooth(&self) -> bool {
        matches!(self, Self::Smooth(_))
    }

    /// How far the batter stands out along its normal, `h` mm above the wall's base. For a face shaped by points,
    /// use [`face_offset_at`] to evaluate the displacement at a station and height.
    pub fn offset(&self, h: f64, height: f64) -> f64 {
        match self {
            FaceShape::Batter(b) => b.offset(h, height),
            FaceShape::Points(_) | FaceShape::Smooth(_) => 0.0,
        }
    }

    /// The heights over the base where its offset bends.
    pub fn knots(&self) -> Vec<f64> {
        match self {
            FaceShape::Batter(b) => b.profile.iter().map(|p| p[0]).collect(),
            FaceShape::Points(_) | FaceShape::Smooth(_) => Vec::new(),
        }
    }
}

/// A battered face: by one of an `angle` from plumb (degrees, positive leaning out as it rises), an offset at the wall's
/// `top` (mm along the outward normal, in between in proportion to the height; the top its constraint gives it, which an
/// attached top doesn't change: under a roof the face leans on at that rate), or a `profile` of `[height, offset]`
/// points (mm over the base), straight between them from no offset at the base and plumb past the last: a scarp is one
/// point, a curved batter several.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Batter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profile: Vec<[f64; 2]>,
}

impl Batter {
    pub fn offset(&self, h: f64, height: f64) -> f64 {
        // Below its base (what a wall's base attached lower reaches), plumb.
        if h <= 0.0 {
            return 0.0;
        }
        if let Some(a) = self.angle {
            return h * a.to_radians().tan();
        }
        if let Some(t) = self.top {
            return if height > 0.0 { t * h / height } else { 0.0 };
        }
        let mut prev = [0.0, 0.0];
        for p in &self.profile {
            if h <= p[0] {
                let run = p[0] - prev[0];
                return if run > 0.0 { prev[1] + (p[1] - prev[1]) * (h - prev[0]) / run } else { p[1] };
            }
            prev = *p;
        }
        prev[1]
    }

    /// Why it can't be, if it can't: one of its three ways given, each finite and in range.
    pub fn check(&self) -> Result<(), String> {
        let given = usize::from(self.angle.is_some()) + usize::from(self.top.is_some()) + usize::from(!self.profile.is_empty());
        if given != 1 {
            return Err("a batter takes one of `angle`, `top` or `profile`".into());
        }
        if let Some(a) = self.angle
            && !(a.is_finite() && a.abs() <= MAX_BATTER)
        {
            return Err(format!("batter angle {a}° isn't between -{MAX_BATTER}° and {MAX_BATTER}° from plumb"));
        }
        if let Some(t) = self.top
            && !(t.is_finite() && t.abs() <= MAX_COORD)
        {
            return Err(format!("batter top offset {t} isn't a length in mm"));
        }
        if self.profile.len() > MAX_PROFILE {
            return Err(format!("a batter profile has {} points, more than {MAX_PROFILE}", self.profile.len()));
        }
        let mut below = 0.0;
        for p in &self.profile {
            if !(p.iter().all(|x| x.is_finite() && x.abs() <= MAX_COORD) && p[0] > below) {
                return Err(format!(
                    "batter profile point [{}, {}]: heights must rise from above 0, each over the last, offsets be lengths in mm",
                    p[0], p[1]
                ));
            }
            below = p[0];
        }
        Ok(())
    }
}

/// How far along a face the end of it stands from the corner it parts from, mm, until it is bent ([`Shaper::twinned`]).
const TWIN: f64 = 1e-3;

/// Which band takes up a shaped face's change: the marked layer, otherwise the thickest structure layer, then the
/// thickest layer. An unlayered wall varies across its full thickness.
pub fn variable_layer(layers: &[Layer]) -> usize {
    let thickest = |pick: &dyn Fn(&Layer) -> bool| {
        layers
            .iter()
            .enumerate()
            .filter(|(_, l)| pick(l))
            .max_by(|(i, a), (j, b)| a.thickness.total_cmp(&b.thickness).then(j.cmp(i)))
            .map(|(k, _)| k)
    };
    layers
        .iter()
        .position(|l| l.variable)
        .or_else(|| thickest(&|l| l.function == Function::Structure))
        .or_else(|| thickest(&|_| true))
        .unwrap_or(0)
}

/// A shaped wall's deformation: where a point of its unshaped solid goes at a height. Of a plumb wall ending on a shaped
/// one's face, only its end, which follows that face.
pub(crate) struct Shaper {
    axis: Axis,
    base: f64,
    height: f64,
    exterior: Option<Batter>,
    interior: Option<Batter>,
    fields: [Option<PointField>; 2],
    /// Its faces' and layers' boundaries, mm to the left of its location line, exterior first.
    bounds: Vec<f64>,
    /// The band of `bounds` that stretches.
    var: usize,
    /// Its caps, start and end: points on them slide along them, or follow the face of the wall they end on.
    caps: [Cap; 2],
}

/// A wall's cap, as a shaped wall's deformation reads it.
#[derive(Default)]
struct Cap {
    ring: Vec<P2>,
    /// The neighbours' face lines at its first and last corners (a point, a way): a face moved past its corner ends there.
    lines: [Option<(P2, P2)>; 2],
    /// The shaped wall it ends on, through its face: that wall's deformation, and its face's offset.
    host: Option<(Box<Shaper>, f64)>,
    projection: OnceLock<Option<CapProjection>>,
}

/// A shaped host face projected back along a straight branch to its nominal join plane.
struct CapProjection {
    field: PointField,
    shear: f64,
    nominal: f64,
    start: f64,
    covered: [f64; 2],
}

impl CapProjection {
    fn new(host: &Shaper, nominal: f64, way: P2) -> Option<Self> {
        let exterior = host.bounds.first().is_some_and(|off| *off == nominal);
        let field = host.fields[usize::from(!exterior)].as_ref().filter(|f| f.is_smooth())?;
        let along = host.axis.tangent(0.0);
        let across = along.cross(way);
        if across.abs() < 1e-8 || along.dot(way).abs() < 1e-8 {
            return None;
        }
        let shear = along.dot(way) / across;
        let (field, start, covered) = field.project_cap(if exterior { -shear } else { shear })?;
        Some(Self { field, shear, nominal, start, covered: covered.map(|s| s - start) })
    }

    fn uv(&self, host: &Shaper, p: [f64; 3]) -> P2 {
        let u = host.axis.tangent(0.0);
        let delta = P2(p[0], p[1]) - host.axis.start;
        let (at, off) = (delta.dot(u), delta.dot(u.perp()));
        P2(at - self.shear * (off - self.nominal) - self.start, p[2] - host.base)
    }

    fn covers(&self, host: &Shaper, p: [f64; 3]) -> bool {
        let P2(s, h) = self.uv(host, p);
        s >= self.covered[0] - 1e-7 && s <= self.covered[1] + 1e-7 && h >= -1e-7 && h <= host.height + 1e-7
    }
}

struct ProjectedField<'a> {
    wall: &'a Shaper,
    field: &'a PointField,
    cap: Option<&'a CapProjection>,
}

impl ProjectedField<'_> {
    fn uv(&self, p: [f64; 3]) -> P2 {
        self.cap.map_or_else(|| self.wall.uv(p), |cap| cap.uv(self.wall, p))
    }
}

/// What a point of a ring is to the deformation: any point; or at a cap's corner where a neighbour's face line runs on,
/// the end of the face there (which ends on that line once moved past the corner) or the corner itself (which then stays).
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Any,
    Face,
    Corner,
}

impl Shaper {
    /// Wall `w`'s own, if it is shaped; its caps not known (a point slides square to it).
    pub(crate) fn of(m: &Model, w: &Wall) -> Option<Shaper> {
        if w.shape.is_empty() {
            return None;
        }
        Some(Shaper::own(m, w))
    }

    fn own(m: &Model, w: &Wall) -> Shaper {
        let fields = [Face::Exterior, Face::Interior]
            .map(|face| w.shape.face(face).as_ref().and_then(|shape| PointField::for_face(face_outline(m, w), shape)));
        Self::with_fields(m, w, fields)
    }

    fn with_fields(m: &Model, w: &Wall, fields: [Option<PointField>; 2]) -> Shaper {
        let layers = m.type_layers("wall", &w.type_name);
        let base = m.own_base(w);
        let batter = |face| match w.shape.face(face) {
            Some(FaceShape::Batter(b)) => Some(b.clone()),
            _ => None,
        };
        Shaper {
            axis: Axis::of(w),
            base,
            height: m.own_top(w) - base,
            exterior: batter(Face::Exterior),
            interior: batter(Face::Interior),
            fields,
            bounds: super::boundaries(m, w),
            var: if layers.is_empty() { 0 } else { variable_layer(layers) },
            caps: Default::default(),
        }
    }

    /// Wall `id`'s, with its caps joined to the walls `keep` keeps: if it is shaped, or ends on the face of one that is.
    pub(crate) fn of_id(m: &Model, id: Id, index: Option<&super::Index>, keep: &impl Fn(&Wall) -> bool) -> Option<Shaper> {
        let w = m.wall(id)?;
        let caps = [false, true].map(|at_end| {
            let (ring, lines, on) = super::cap_info(m, id, at_end, index, keep);
            let host = on.and_then(|(other, left)| {
                let o = m.wall(other)?;
                let s = Shaper::of(m, o)?;
                let (ext, int) = super::faces(m, o);
                Some((Box::new(s), if left { ext } else { int }))
            });
            Cap { ring, lines, host, ..Cap::default() }
        });
        if w.shape.is_empty() && caps.iter().all(|c| c.host.is_none()) {
            return None;
        }
        let mut s = Shaper::own(m, w);
        s.caps = caps;
        Some(s)
    }

    /// How far the exterior and the interior face stand out at height `z`, each along its own outward normal.
    pub(crate) fn shifts(&self, z: f64) -> (f64, f64) {
        self.shifts_at(self.axis.length() / 2.0, z)
    }

    fn shifts_at(&self, station: f64, z: f64) -> (f64, f64) {
        let h = z - self.base;
        let at = |n: usize, f: &Option<Batter>| {
            let uv = P2(station, h);
            self.fields[n].as_ref().map_or_else(|| f.as_ref().map_or(0.0, |f| f.offset(h, self.height)), |f| f.plane(uv).at(uv))
        };
        (at(0, &self.exterior), at(1, &self.interior))
    }

    /// The heights where its faces' offsets bend, or those of the face it ends on, absolute.
    pub(crate) fn knots(&self) -> Vec<f64> {
        let mut out: Vec<f64> =
            [&self.exterior, &self.interior].into_iter().flatten().flat_map(|b| &b.profile).map(|p| self.base + p[0]).collect();
        for c in &self.caps {
            if let Some((host, _)) = &c.host {
                out.extend(host.knots());
            }
        }
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        out
    }

    /// Where the line `off` mm to the left of the location line lies at height `z`.
    pub(crate) fn offset(&self, off: f64, z: f64) -> f64 {
        self.offset_at(off, self.axis.length() / 2.0, z)
    }

    pub(crate) fn offset_at(&self, off: f64, station: f64, z: f64) -> f64 {
        let (de, di) = self.shifts_at(station, z);
        let (Some(&a), Some(&b)) = (self.bounds.get(self.var), self.bounds.get(self.var + 1)) else { return off + de };
        if off >= a - 1e-9 {
            off + de
        } else if off <= b + 1e-9 {
            off - di
        } else {
            let t = (a - off) / (a - b);
            off + de * (1.0 - t) - di * t
        }
    }

    /// Face offset to the left of the axis and its outward displacement gradient along and up the wall.
    pub(crate) fn face(&self, exterior: bool, station: f64, z: f64) -> (f64, P2) {
        let (Some(&ext), Some(&int)) = (self.bounds.first(), self.bounds.last()) else { return (0.0, P2::default()) };
        let off = if exterior { ext } else { int };
        let at = P2(station, z - self.base);
        if let Some(field) = &self.fields[usize::from(!exterior)] {
            let plane = field.plane(at);
            let sign = if exterior { 1.0 } else { -1.0 };
            return (off + sign * plane.at(at), plane.g);
        }
        let lean = |z: f64| {
            let (de, di) = self.shifts_at(station, z);
            if exterior { de } else { di }
        };
        (self.offset_at(off, station, z), P2(0.0, (lean(z + 0.5) - lean(z - 0.5)).clamp(-1e6, 1e6)))
    }

    /// The way the face that looked along `way` (level, square to the wall) before the wall was bent looks now at `p`: that of
    /// the exterior or the interior face there, which the layers on its side of the variable one follow.
    pub(crate) fn looks(&self, p: [f64; 3], way: [f64; 3]) -> [f64; 3] {
        let (s, _) = self.axis.project(P2(p[0], p[1]));
        let along = self.axis.tangent(s);
        let exterior = P2(way[0], way[1]).dot(along.perp()) > 0.0;
        let (_, slope) = self.face(exterior, s, p[2]);
        let long = (1.0 + slope.0 * slope.0 + slope.1 * slope.1).sqrt();
        [(way[0] - along.0 * slope.0) / long, (way[1] - along.1 * slope.0) / long, -slope.1 / long]
    }

    /// Identify side triangles by their position on a surveyed facet, even when it turns steeply.
    pub(crate) fn side_at(&self, p: [f64; 3], normal: [f64; 3]) -> Option<Face> {
        let (s, off) = self.axis.project(P2(p[0], p[1]));
        let along = self.axis.tangent(s);
        let across = P2(normal[0], normal[1]).dot(along.perp());
        if across.abs() < 1e-10 {
            return None;
        }
        let exterior = across > 0.0;
        let side = if exterior { Face::Exterior } else { Face::Interior };
        let (expected, _) = self.face(exterior, s, p[2]);
        ((expected - off).abs() <= 1e-3).then_some(side)
    }

    fn uv(&self, p: [f64; 3]) -> P2 {
        let q = P2(p[0], p[1]);
        let along = if self.axis.arc().is_none() { (q - self.axis.start).dot(self.axis.tangent(0.0)) } else { self.axis.project(q).0 };
        P2(along, p[2] - self.base)
    }

    fn fields(&self) -> impl Iterator<Item = (&Shaper, &PointField)> {
        self.fields.iter().flatten().map(move |f| (self, f)).chain(
            self.caps.iter().filter_map(|c| c.host.as_ref()).flat_map(|(s, _)| s.fields.iter().flatten().map(move |f| (s.as_ref(), f))),
        )
    }

    fn projected_fields(&self, points: impl Iterator<Item = [f64; 3]> + Clone) -> Vec<ProjectedField<'_>> {
        let mut fields: Vec<_> = self.fields.iter().flatten().map(|field| ProjectedField { wall: self, field, cap: None }).collect();
        let straight_and_plain =
            self.axis.arc().is_none() && self.fields.iter().all(Option::is_none) && self.exterior.is_none() && self.interior.is_none();
        for cap in &self.caps {
            let Some((host, nominal)) = &cap.host else { continue };
            let projected = straight_and_plain
                .then(|| cap.projection.get_or_init(|| CapProjection::new(host, *nominal, self.axis.tangent(0.0))).as_ref())
                .flatten()
                .filter(|projection| points.clone().all(|p| projection.covers(host, p)));
            if let Some(projection) = projected {
                fields.push(ProjectedField { wall: host, field: &projection.field, cap: Some(projection) });
            } else {
                fields.extend(host.fields.iter().flatten().map(|field| ProjectedField { wall: host, field, cap: None }));
            }
        }
        fields
    }

    fn spatial(&self) -> bool {
        self.fields().next().is_some()
    }

    fn facets(&self, n: usize) -> Cow<'_, [super::shape_points::Facet]> {
        if let Some(field) = &self.fields[n] {
            return Cow::Borrowed(&field.facets);
        }
        let face = if n == 0 { &self.exterior } else { &self.interior };
        let mut heights = vec![0.0];
        heights.extend(face.iter().flat_map(|b| b.profile.iter().map(|p| p[0])).filter(|h| *h > 0.0 && *h < self.height));
        heights.push(self.height);
        let length = self.axis.length();
        let shift = |h| face.as_ref().map_or(0.0, |f| f.offset(h, self.height));
        Cow::Owned(
            heights
                .windows(2)
                .flat_map(|h| {
                    let (lo, hi) = (h[0], h[1]);
                    let g = (shift(hi) - shift(lo)) / (hi - lo);
                    let plane = Plane { z: shift(lo) - g * lo, g: P2(0.0, g) };
                    let (a, b, c, d) = (P2(0.0, lo), P2(length, lo), P2(length, hi), P2(0.0, hi));
                    [([a, b, c], plane), ([a, c, d], plane)]
                })
                .collect(),
        )
    }

    fn thickness(&self, nominal: f64) -> (f64, f64, f64) {
        let (exterior, interior) = (self.facets(0), self.facets(1));
        let index = self.fields[1].as_ref().and_then(PointField::facet_index);
        let fallback = (index.is_none() && self.fields[0].as_ref().is_some_and(PointField::is_smooth)).then(|| FacetIndex::new(&interior));
        super::shape_points::thickness(&exterior, &interior, index.or(fallback.as_ref()), nominal, self.axis.length() * self.height)
    }

    fn intersect_face(&self, face: f64, z: f64, original: P2, a: P2, way: P2) -> Option<P2> {
        let exterior = self.bounds.first().is_some_and(|off| *off == face);
        let sign = if exterior { 1.0 } else { -1.0 };
        let intersect = |s| {
            let (moved, gradient) = self.face(exterior, s, z);
            let tangent = self.axis.tangent(s);
            let q = self.axis.at(s, moved);
            let face_way = tangent + tangent.perp() * (sign * gradient.0);
            geom::line_intersection(a, a + way, q, q + face_way)
        };
        let first = intersect(self.axis.project(original).0);
        let Some(field) = &self.fields[usize::from(!exterior)] else { return first };
        let on_face = |q: P2| {
            let (s, off) = self.axis.project(q);
            (off - self.offset_at(face, s, z)).abs() <= 1e-6
        };
        if first.is_some_and(on_face) {
            return first;
        }
        // The intersection on the original facet can reach past a crease. Test each segment of the face at this height.
        let length = self.axis.length();
        let h = z - self.base;
        let mut stations = vec![0.0];
        stations.extend(field.breaks(P2(0.0, h), P2(length, h)).into_iter().map(|t| t * length));
        stations.push(length);
        stations
            .windows(2)
            .map(|w| (w[0] + w[1]) * 0.5)
            .chain([-1.0, length + 1.0])
            .filter_map(intersect)
            .filter(|&q| on_face(q))
            .min_by(|p, q| p.dist(original).total_cmp(&q.dist(original)))
    }

    /// `ring` (closed, or a line), each corner of a cap where a neighbour's face line runs on given twice: the face's end and
    /// the corner, in the order the ring passes them.
    fn expand(&self, ring: &[P2], closed: bool) -> Vec<(P2, Role)> {
        let on_cap = |c: &Cap, q: P2| c.ring.windows(2).any(|w| geom::dist_to_segment(q, w[0], w[1]) <= 1e-6);
        let n = ring.len();
        let mut out = Vec::with_capacity(n + 4);
        for (i, p) in ring.iter().enumerate() {
            let corner = self.caps.iter().find(|c| {
                c.host.is_none()
                    && [(c.ring.first(), c.lines[0]), (c.ring.last(), c.lines[1])]
                        .iter()
                        .any(|(q, line)| line.is_some() && q.is_some_and(|q| q.dist(*p) <= 1e-6))
            });
            let Some(cap) = corner else {
                out.push((*p, Role::Any));
                continue;
            };
            // The side the ring comes from: along the cap, the corner first; along the face, the face's end first.
            let before = if closed { Some(ring[(i + n - 1) % n]) } else { i.checked_sub(1).and_then(|k| ring.get(k).copied()) };
            let after = if closed { Some(ring[(i + 1) % n]) } else { ring.get(i + 1).copied() };
            let along = |q: Option<P2>| q.is_some_and(|q| q.dist(*p) > 1e-6 && on_cap(cap, q));
            let cap_first = if before.is_some() { along(before) } else { !along(after) };
            if cap_first {
                out.push((*p, Role::Corner));
                out.push((*p, Role::Face));
            } else {
                out.push((*p, Role::Face));
                out.push((*p, Role::Corner));
            }
        }
        out
    }

    /// Where the point `p` of the unshaped wall in plan lies at height `z`: moved square to the wall, along its cap, or
    /// onto the face it ends on.
    fn place(&self, p: P2, role: Role, z: f64) -> P2 {
        let (s, off) = self.axis.project(p);
        let to = self.offset_at(off, s, z);
        // Square to the wall from where it is: past the axis' end too, where a corner's outer face runs on.
        let square = match self.axis.arc() {
            Some((c, _, _, sweep)) => (c - p).unit() * sweep.signum(),
            None => self.axis.tangent(s).perp(),
        };
        let (a, t) = (p + square * (to - off), self.axis.tangent(s));
        for cap in &self.caps {
            let n = cap.ring.len();
            if n < 2 || !cap.ring.windows(2).any(|w| geom::dist_to_segment(p, w[0], w[1]) <= 1e-6) {
                continue;
            }
            // On the face of a shaped wall it ends on: where that face is at this height.
            if let Some((host, face)) = &cap.host {
                return host.intersect_face(*face, z, p, a, t).unwrap_or(a);
            }
            if (to - off).abs() < 1e-9 {
                return p;
            }
            // A corner inside the cap is the node its neighbours share: it stays.
            if cap.ring[1..n - 1].iter().any(|c| c.dist(p) <= 1e-6) {
                return p;
            }
            // A point between its corners slides along its own edge, no further than a corner that stays: past it, the next
            // edge that crosses its way may be the far side of the wall.
            let ends = [cap.ring[0], cap.ring[n - 1]];
            let own = cap.ring.windows(2).position(|w| geom::dist_to_segment(p, w[0], w[1]) <= 1e-6);
            if let Some(i) = own.filter(|_| ends.iter().all(|e| e.dist(p) > 1e-6)) {
                let (c, d) = (cap.ring[i], cap.ring[i + 1]);
                // An edge along the wall gives it nowhere to slide.
                let Some(x) = geom::line_intersection(a, a + t, c, d) else { return p };
                let along = (x - c).dot(d - c);
                if along < 0.0 && i > 0 {
                    return c;
                }
                if along > (d - c).dot(d - c) && i < n - 2 {
                    return d;
                }
            }
            let mut best: Option<(P2, Option<usize>)> = None;
            for (i, w) in cap.ring.windows(2).enumerate() {
                let (c, d) = (w[0], w[1]);
                let Some(x) = geom::line_intersection(a, a + t, c, d) else { continue };
                let len2 = (d - c).dot(d - c);
                let along = if len2 > 0.0 { (x - c).dot(d - c) / len2 } else { 0.0 };
                // The cap's first and last edges run on past its corners; which corner it passed, if it did.
                let past = if i == 0 && along < -1e-9 {
                    Some(0)
                } else if i == n - 2 && along > 1.0 + 1e-9 {
                    Some(1)
                } else {
                    None
                };
                if (along >= -1e-9 || i == 0) && (along <= 1.0 + 1e-9 || i == n - 2) && best.is_none_or(|(b, _)| x.dist(p) < b.dist(p)) {
                    best = Some((x, past));
                }
            }
            return match best {
                // Past a corner a neighbour's face made: the face ends on that face's line, the corner staying.
                Some((x, Some(k))) => match (cap.lines[k], role) {
                    (Some(_), Role::Corner) => {
                        if k == 0 {
                            cap.ring[0]
                        } else {
                            cap.ring[n - 1]
                        }
                    }
                    (Some((q, way)), _) => geom::line_intersection(a, a + t, q, q + way).unwrap_or(x),
                    (None, _) => x,
                },
                Some((x, None)) => x,
                None => a,
            };
        }
        if (to - off).abs() < 1e-9 { p } else { a }
    }

    /// Where the point `p` of the unshaped wall in plan lies at height `z`.
    pub(crate) fn point(&self, p: P2, z: f64) -> P2 {
        self.place(p, Role::Any, z)
    }

    /// The opposite side's point field cannot move this side. Avoid overlaying two independent
    /// triangulations when asking for one chart, especially on walls surveyed from both sides.
    pub(crate) fn for_side(mut self, side: Face) -> Self {
        self.fields[usize::from(side == Face::Exterior)] = None;
        self
    }

    /// Keep the original displacement for lifting a survey off a shortened face. If a corner has slid
    /// past an interior control, the solid's triangles can fold back over each other in station and height.
    /// In that case intersect the field with the joined outline so each patch is counted exactly once.
    pub(crate) fn finish_side(
        mut self,
        side: Face,
        outline: &[Vec<P2>],
        facets: &mut Vec<super::shape_points::Facet>,
    ) -> Vec<super::shape_points::Facet> {
        let Some(field) = self.fields[usize::from(side == Face::Interior)].take() else { return Vec::new() };
        let area: f64 = outline.iter().map(|ring| geom::area(ring).abs()).sum();
        let covered: f64 = facets.iter().map(|(r, _)| geom::area(r)).sum();
        if (area - covered).abs() > 1e-6_f64.max(area * 1e-10) {
            facets.clear();
            for piece in outline.iter().flat_map(|ring| super::convex_pieces(ring)) {
                let flat = Plane::flat(0.0).lift(&piece);
                for part in field.partition(&flat, |[u, v, _]| P2(u, v)) {
                    let polygon: Vec<_> = part.into_iter().map(|[u, v, _]| P2(u, v)).collect();
                    let Some((&a, rest)) = polygon.split_first() else { continue };
                    let plane = field.plane(geom::centroid(&polygon));
                    for pair in rest.windows(2) {
                        let tri = [a, pair[0], pair[1]];
                        if geom::area(&tri) > 1e-9 {
                            facets.push((tri, plane));
                        }
                    }
                }
            }
        }
        field.facets
    }

    /// One end of a side, from bottom to top. Split the edge at the same profile knots and point-field
    /// boundaries as the solid, so a chart follows the corner between its lowest and highest points too.
    pub(crate) fn side_edge(&self, a: [f64; 3], b: [f64; 3]) -> Vec<[f64; 3]> {
        let mut cuts = vec![0.0, 1.0];
        cuts.extend(self.knots().into_iter().filter(|z| a[2] < *z && *z < b[2]).map(|z| (z - a[2]) / (b[2] - a[2])));
        for f in self.projected_fields([a, b].into_iter()) {
            cuts.extend(f.field.breaks(f.uv(a), f.uv(b)));
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-10);
        cuts.into_iter()
            .map(|t| {
                let [x, y, z] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
                let q = self.point(P2(x, y), z);
                [q.0, q.1, z]
            })
            .collect()
    }

    /// A ring (`closed`) or a line in plan as it lies at height `z`: a corner a face may move past given twice.
    pub(crate) fn ring_at(&self, ring: &[P2], z: f64, closed: bool) -> Vec<P2> {
        let expanded;
        let ring = if self.spatial() && ring.len() >= 2 {
            let mut points = Vec::new();
            let field_projections = self.projected_fields(ring.iter().map(|p| [p.0, p.1, z]));
            let mut last = ring[0];
            for (a, b) in geom::ring_edges(ring).take(if closed { ring.len() } else { ring.len() - 1 }) {
                points.push(a);
                let mut breaks: Vec<_> =
                    field_projections.iter().flat_map(|f| f.field.breaks(f.uv([a.0, a.1, z]), f.uv([b.0, b.1, z]))).collect();
                breaks.sort_by(f64::total_cmp);
                points.extend(breaks.into_iter().map(|k| a + (b - a) * k));
                last = b;
            }
            if !closed {
                points.push(last);
            }
            expanded = points;
            &expanded
        } else {
            ring
        };
        let mut out: Vec<P2> = self.expand(ring, closed).into_iter().map(|(p, role)| self.place(p, role, z)).collect();
        out.dedup_by(|a, b| a.dist(*b) < 1e-9);
        if closed && out.len() > 1 && out.first().zip(out.last()).is_some_and(|(a, b)| a.dist(*b) < 1e-9) {
            out.pop();
        }
        out
    }

    /// A ring in plan as it lies at height `z`.
    pub(crate) fn ring(&self, ring: &[P2], z: f64) -> Vec<P2> {
        self.ring_at(ring, z, true)
    }

    /// The prism `ring` from `bottom` up to `top` as closed triangles, outward: each corner's edge bent at the knots.
    pub(crate) fn mesh(&self, ring: &[P2], bottom: Plane, top: Plane) -> Vec<[[f64; 3]; 3]> {
        let mut ring: Vec<P2> = ring.to_vec();
        ring.dedup_by(|a, b| a.dist(*b) < 1e-9);
        if ring.len() > 1 && ring.first().zip(ring.last()).is_some_and(|(a, b)| a.dist(*b) < 1e-9) {
            ring.pop();
        }
        if ring.len() < 3 {
            return Vec::new();
        }
        if self.spatial() {
            return self.deform_mesh(&super::slant::closed(bottom.lift(&ring), top.lift(&ring)));
        }
        if geom::area(&ring) < 0.0 {
            ring.reverse();
        }
        let knots = self.knots();
        let corners = self.expand(&ring, true);
        let columns: Vec<Vec<[f64; 3]>> = corners
            .iter()
            .map(|&(p, role)| {
                let (z0, z1) = (bottom.at(p), top.at(p));
                let mut zs = vec![z0];
                zs.extend(knots.iter().copied().filter(|k| *k > z0 + 1e-6 && *k < z1 - 1e-6));
                if z1 > z0 + 1e-6 {
                    zs.push(z1);
                }
                zs.into_iter()
                    .map(|z| {
                        let q = self.place(p, role, z);
                        [q.0, q.1, z]
                    })
                    .collect()
            })
            .collect();
        let mut out = Vec::new();
        let mut push = |t: [[f64; 3]; 3]| {
            let (u, v) = (sub(t[1], t[0]), sub(t[2], t[0]));
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            if n.iter().map(|x| x * x).sum::<f64>() > 1e-12 {
                out.push(t);
            }
        };
        let n = columns.len();
        for i in 0..n {
            let (a, b) = (&columns[i], &columns[(i + 1) % n]);
            let (mut x, mut y) = (0, 0);
            while x + 1 < a.len() || y + 1 < b.len() {
                let up_a = x + 1 < a.len() && (y + 1 >= b.len() || a[x + 1][2] <= b[y + 1][2]);
                if up_a {
                    push([a[x], b[y], a[x + 1]]);
                    x += 1;
                } else {
                    push([a[x], b[y], b[y + 1]]);
                    y += 1;
                }
            }
        }
        // Its bottom and its top: the ring as it lies there, each triangled (repeated corners are passed over).
        for top_side in [false, true] {
            let end = |c: &Vec<[f64; 3]>| if top_side { c.last().copied() } else { c.first().copied() };
            let pts: Vec<[f64; 3]> = columns.iter().filter_map(end).collect();
            if pts.len() != n {
                continue;
            }
            let plan: Vec<P2> = pts.iter().map(|q| P2(q[0], q[1])).collect();
            for [i, j, k] in geom::triangulate(&plan) {
                let (Some(&a), Some(&b), Some(&c)) = (pts.get(i), pts.get(j), pts.get(k)) else { continue };
                let ccw = (plan[j] - plan[i]).cross(plan[k] - plan[i]) > 0.0;
                // Up on top, down underneath, whichever way the triangulation turned it.
                if ccw == top_side {
                    push([a, b, c]);
                } else {
                    push([a, c, b]);
                }
            }
        }
        out
    }

    /// Whether `p` lies on one of its caps where a neighbour's face line runs on: a corner two walls share, past which the
    /// end of a face that moves out follows that line.
    fn on_shared_cap(&self, p: P2) -> bool {
        self.caps.iter().any(|c| {
            c.host.is_none()
                && c.lines.iter().any(Option::is_some)
                && c.ring.windows(2).any(|w| geom::dist_to_segment(p, w[0], w[1]) <= 1e-6)
        })
    }

    /// `ring`, the wall's, with, beside each corner of it that a neighbour shares, a twin [`TWIN`] along the face: the corner
    /// stays when the wall is bent, while its twin, the end of the face, follows the face past it. `twins` gets each twin
    /// and the corner it stands for. Rings given their twins still share every edge, so they can be welded into one solid
    /// before it is bent. A face of points moves its corner with it, as the wall's own solid has it.
    pub(crate) fn twinned(&self, ring: &[P2], twins: &mut Vec<(P2, P2)>) -> Vec<P2> {
        if self.spatial() {
            return ring.to_vec();
        }
        let n = ring.len();
        let mut out = Vec::with_capacity(n + 4);
        for (i, &p) in ring.iter().enumerate() {
            let (before, after) = (ring[(i + n - 1) % n], ring[(i + 1) % n]);
            let leaves = |q: P2| self.on_shared_cap(p) && q.dist(p) > 2.0 * TWIN && !self.on_shared_cap(q);
            let mut twin = |q: P2| {
                let t = p + (q - p).unit() * TWIN;
                twins.push((t, p));
                t
            };
            match (leaves(before), leaves(after)) {
                (true, false) => out.extend([twin(before), p]),
                (false, true) => out.extend([p, twin(after)]),
                _ => out.push(p),
            }
        }
        out
    }

    /// The closed solid `tris`, made of [`Self::twinned`] rings, bent as the wall is: still closed, each triangle turned as
    /// it was.
    pub(crate) fn bend(&self, tris: &[[[f64; 3]; 3]], twins: &[(P2, P2)]) -> Vec<[[f64; 3]; 3]> {
        let place = |p: [f64; 3]| {
            let q = P2(p[0], p[1]);
            // On a cap, between where the corners either side of it go: a cap is as straight there as the wall's own.
            let edge = self.caps.iter().flat_map(|c| c.ring.windows(2)).find(|w| geom::dist_to_segment(q, w[0], w[1]) <= 1e-6);
            let q = if let Some(&[a, b]) = edge {
                let (from, to) = (self.place(a, Role::Corner, p[2]), self.place(b, Role::Corner, p[2]));
                from + (to - from) * (a.dist(q) / a.dist(b)).clamp(0.0, 1.0)
            } else if let Some((_, point)) = twins.iter().find(|(twin, _)| twin.dist(q) <= TWIN) {
                self.place(*point, Role::Face, p[2])
            } else {
                self.place(q, Role::Any, p[2])
            };
            [q.0, q.1, p[2]]
        };
        let bent = if self.spatial() {
            self.deform_with(tris, &self.knots(), true, |p| {
                let q = self.place(P2(p[0], p[1]), Role::Any, p[2]);
                [q.0, q.1, p[2]]
            })
        } else {
            self.deform_with(tris, &self.knots(), true, place)
        };
        joined(bent)
    }

    /// `whole`, the wall's bent solid, taken apart into its layers, the exterior one first: cut where the shaped faces put
    /// the boundaries between them. The solid is laid out flat, along the wall, across it and up, where every boundary is a
    /// plane; cut there; and each layer bent again. So the layers hold between them all of the wall, whatever its corners
    /// do, the outermost and the innermost taking what lies past them.
    pub(crate) fn layers(&self, whole: &[[[f64; 3]; 3]]) -> Result<Vec<Vec<[[f64; 3]; 3]>>, String> {
        let between = self.bounds.get(1..self.bounds.len().saturating_sub(1)).unwrap_or_default();
        if between.is_empty() || whole.is_empty() {
            return Ok(vec![whole.to_vec()]);
        }
        // Laid out, a surveyed face's facets lie in one plane: joined, the cuts and what they leave are as light as a flat
        // wall's, and get their facets back when they are bent.
        // The variable layer is stretched and the others only moved, so an edge that crosses from one to the other, as a
        // corner's cap does, turns there once laid out: it gets a point where it crosses.
        let past = |p: [f64; 3], inner: bool| {
            let (s, off) = self.axis.project(P2(p[0], p[1]));
            let (de, di) = self.shifts_at(s, p[2]);
            let edge = |i: usize, by: f64| self.bounds.get(i).map_or(0.0, |b| off - (b + by));
            if inner { edge(self.var + 1, -di) } else { edge(self.var, de) }
        };
        let mut rest = Vec::with_capacity(whole.len());
        for t in whole {
            let pieces = super::shape_points::split(t.to_vec(), |p| past(p, false));
            for piece in pieces.into_iter().flat_map(|p| super::shape_points::split(p, |p| past(p, true))) {
                let points: Vec<_> = piece.into_iter().map(|p| self.laid_out(p)).collect();
                let Some((&a, others)) = points.split_first() else { continue };
                rest.extend(others.windows(2).map(|w| [a, w[0], w[1]]));
            }
        }
        let mut rest = crate::divide::tidied(&joined(rest)).map_err(|e| e.to_string())?;
        let mut out = Vec::with_capacity(between.len() + 1);
        for off in between {
            if rest.is_empty() {
                out.push(Vec::new());
                continue;
            }
            let (layer, under) = crate::divide::cut_plane(&rest, [0.0, *off, 0.0], [0.0, 1.0, 0.0]).map_err(|e| e.to_string())?;
            out.push(self.bent_again(&layer));
            rest = under;
        }
        out.push(self.bent_again(&rest));
        Ok(out)
    }

    /// `flat`, laid out ([`Self::laid_out`]), bent as the wall is.
    fn bent_again(&self, flat: &[[[f64; 3]; 3]]) -> Vec<[[f64; 3]; 3]> {
        let (knots, length) = (self.knots(), self.axis.length());
        let mut out = Vec::new();
        for t in flat {
            let mut pieces = vec![t.to_vec()];
            for &z in &knots {
                pieces = pieces.into_iter().flat_map(|p| super::shape_points::split(p, |q| q[2] - z)).collect();
            }
            for f in self.fields.iter().flatten() {
                pieces = pieces.into_iter().flat_map(|p| f.partition(&p, |q| P2(q[0], q[2] - self.base))).collect();
            }
            for piece in pieces {
                let bent = |[s, off, z]: [f64; 3]| {
                    let q = self.axis.at(s, self.offset_at(off, s.clamp(0.0, length), z));
                    [q.0, q.1, z]
                };
                if let [a, b, c] = piece.as_slice() {
                    out.push([bent(*a), bent(*b), bent(*c)]);
                } else if self.fields.iter().all(Option::is_none) {
                    let points: Vec<_> = piece.into_iter().map(bent).collect();
                    let Some((&a, rest)) = points.split_first() else { continue };
                    out.extend(rest.windows(2).map(|w| [a, w[0], w[1]]));
                } else if piece.len() > 3 {
                    // Fan from the interior to keep every subdivision of a shared edge.
                    let middle = std::array::from_fn(|i| piece.iter().map(|q| q[i]).sum::<f64>() / piece.len() as f64);
                    let ring = piece.iter().zip(piece.iter().cycle().skip(1));
                    out.extend(ring.map(|(b, c)| [bent(middle), bent(*b), bent(*c)]));
                }
            }
        }
        joined(out)
    }

    /// The point `p` of the bent wall as how far along the wall it is, past its ends too, how far to the left of the location
    /// line it lay before the wall was bent, and its height.
    fn laid_out(&self, p: [f64; 3]) -> [f64; 3] {
        let q = P2(p[0], p[1]);
        let s = match self.axis.arc() {
            Some((c, r, a0, sweep)) => {
                use std::f64::consts::{PI, TAU};
                let mid = sweep.abs() / 2.0;
                ((sweep.signum() * ((q.1 - c.1).atan2(q.0 - c.0) - a0) - mid + PI).rem_euclid(TAU) - PI + mid) * r
            }
            None => (q - self.axis.start).dot(self.axis.tangent(0.0)),
        };
        [s, self.flat_offset(q, p[2]), p[2]]
    }

    /// Where the point `p` of the bent wall lay before it was bent, square to the wall: a point of a shaped face on the flat
    /// one, of a layer in its band.
    pub(crate) fn unbent(&self, p: [f64; 3]) -> [f64; 3] {
        let q = P2(p[0], p[1]);
        let (s, off) = self.axis.project(q);
        let q = q + self.axis.tangent(s).perp() * (self.flat_offset(q, p[2]) - off);
        [q.0, q.1, p[2]]
    }

    /// How far to the left of the location line the point `q` of the bent wall at height `z` lay before it was bent.
    fn flat_offset(&self, q: P2, z: f64) -> f64 {
        let (s, off) = self.axis.project(q);
        let (de, di) = self.shifts_at(s, z);
        let (Some(&a), Some(&b)) = (self.bounds.get(self.var), self.bounds.get(self.var + 1)) else { return off - de };
        let (outer, inner) = (a + de, b - di);
        if off >= outer {
            off - de
        } else if off <= inner {
            off + di
        } else {
            a - (a - b) * (outer - off) / (outer - inner)
        }
    }

    /// Subdivide at the displacement facets, then deform the triangles and retain their winding.
    pub(crate) fn deform_mesh(&self, tris: &[[[f64; 3]; 3]]) -> Vec<[[f64; 3]; 3]> {
        let place = |p: [f64; 3]| {
            let q = self.point(P2(p[0], p[1]), p[2]);
            [q.0, q.1, p[2]]
        };
        if !self.spatial() {
            return tris.iter().map(|t| t.map(place)).collect();
        }
        self.deform_with(tris, &self.knots(), false, place)
    }

    /// `tris` cut at `heights` and at the displacement facets, each point then where `place` puts it. A triangle
    /// left with no area is dropped unless `all` are asked for: where a strip shrinks to a line at a corner that stays, only
    /// it joins its neighbours on either side.
    fn deform_with(&self, tris: &[[[f64; 3]; 3]], heights: &[f64], all: bool, place: impl Fn([f64; 3]) -> [f64; 3]) -> Vec<[[f64; 3]; 3]> {
        let fields = self.projected_fields(tris.iter().flatten().copied());
        let mut vertices = fields.iter().any(|f| f.field.is_smooth()).then(MeshVertices::default);
        let mut out = Vec::new();
        for t in tris {
            let mut pieces = vec![t.to_vec()];
            for &z in heights {
                pieces = pieces.into_iter().flat_map(|p| super::shape_points::split(p, |q| q[2] - z)).collect();
            }
            for f in &fields {
                pieces = pieces.into_iter().flat_map(|p| f.field.partition(&p, |q| f.uv(q))).collect();
            }
            for p in pieces {
                let mut push = |a, b, c| {
                    let [a, b, c] = vertices.as_mut().map_or([a, b, c], |v| [a, b, c].map(|p| v.canonical(p)));
                    let u = sub(b, a);
                    let v = sub(c, a);
                    let cross = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                    if all || cross.iter().map(|x| x * x).sum::<f64>() > 1e-12 {
                        out.push([a, b, c]);
                    }
                };
                if let [a, b, c] = p.as_slice() {
                    push(place(*a), place(*b), place(*c));
                } else if fields.is_empty() {
                    // Cut at heights alone, no corner of it lies along an edge: a fan from one, which a strip with no width
                    // leaves nothing of, so its neighbours on either side still meet.
                    let points: Vec<_> = p.into_iter().map(&place).collect();
                    let Some((&a, rest)) = points.split_first() else { continue };
                    for w in rest.windows(2) {
                        push(a, w[0], w[1]);
                    }
                } else if p.len() > 3 {
                    // Fan from the interior to keep every subdivision of a shared edge.
                    let middle = std::array::from_fn(|i| p.iter().map(|q| q[i]).sum::<f64>() / p.len() as f64);
                    let a = place(middle);
                    let points: Vec<_> = p.into_iter().map(&place).collect();
                    for (&b, &c) in points.iter().zip(points.iter().cycle().skip(1)) {
                        push(a, b, c);
                    }
                }
            }
        }
        out
    }
}

/// `tris` with the points neighbouring triangles worked out each for itself made one, and those left with no area gone.
fn joined(tris: Vec<[[f64; 3]; 3]>) -> Vec<[[f64; 3]; 3]> {
    let mut vertices = MeshVertices::default();
    tris.into_iter().map(|t| t.map(|p| vertices.canonical(p))).filter(|[a, b, c]| a != b && b != c && c != a).collect()
}

/// Adjacent clipped polygons may compute a shared vertex a few ulps apart. Retain one original coordinate so the edge is
/// identical in the mesh and in exports, even when it falls on a rounding boundary.
#[derive(Default)]
struct MeshVertices {
    cells: HashMap<[i64; 3], Vec<[f64; 3]>>,
}

impl MeshVertices {
    fn canonical(&mut self, p: [f64; 3]) -> [f64; 3] {
        const CELL: f64 = 1e-4;
        let cell = |v: f64| (v / CELL).round() as i64;
        let tolerance = p.map(|x| EPS.max(4.0 * f64::EPSILON * x.abs()));
        let lo: [i64; 3] = std::array::from_fn(|i| cell(p[i] - tolerance[i]));
        let hi: [i64; 3] = std::array::from_fn(|i| cell(p[i] + tolerance[i]));
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    if let Some(&existing) = self
                        .cells
                        .get(&[x, y, z])
                        .into_iter()
                        .flatten()
                        .find(|q| p.iter().zip(*q).zip(tolerance).all(|((a, b), eps)| (a - b).abs() <= eps))
                    {
                        return existing;
                    }
                }
            }
        }
        self.cells.entry(p.map(cell)).or_default().push(p);
        p
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The volume closed triangles hold, mm³ (outward, positive).
pub fn volume(tris: &[[[f64; 3]; 3]]) -> f64 {
    tris.iter()
        .map(|[a, b, c]| {
            (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
        })
        .sum()
}

/// Wall `w`'s thickness up its height, thinnest, thickest and on average (mm): its type's for an unshaped wall.
pub fn thickness_range(m: &Model, w: &Wall) -> (f64, f64, f64) {
    let t = m.thickness(w);
    let Some(s) = Shaper::of(m, w) else { return (t, t, t) };
    if w.shape.has_points() {
        return s.thickness(t);
    }
    let (lo, hi) = (m.base_z(w), m.top_z(w));
    let at = |z: f64| {
        let (de, di) = s.shifts(z);
        t + de + di
    };
    let mut zs = vec![lo];
    zs.extend(s.knots().into_iter().filter(|k| *k > lo && *k < hi));
    zs.push(hi);
    let (mut min, mut max, mut area) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
    for pair in zs.windows(2) {
        let (a, b) = (at(pair[0]), at(pair[1]));
        min = min.min(a).min(b);
        max = max.max(a).max(b);
        area += (a + b) / 2.0 * (pair[1] - pair[0]);
    }
    let avg = if hi > lo { area / (hi - lo) } else { t };
    (min, max, avg)
}

/// How far either face of wall `w` stands out or in at most, mm, up its height: 0 unshaped.
pub fn reach(m: &Model, w: &Wall) -> f64 {
    if w.shape.has_points() {
        let height = m.own_top(w) - m.own_base(w);
        return [&w.shape.exterior, &w.shape.interior]
            .into_iter()
            .flatten()
            .map(|f| match f {
                FaceShape::Batter(b) => {
                    b.profile.iter().filter(|p| p[0] < height).map(|p| p[1].abs()).fold(b.offset(height, height).abs(), f64::max)
                }
                FaceShape::Points(s) | FaceShape::Smooth(s) => s.points.iter().map(|p| p.z.abs()).fold(0.0, f64::max),
            })
            .fold(0.0, f64::max);
    }
    let Some(s) = Shaper::of(m, w) else { return 0.0 };
    let (lo, hi) = (m.base_z(w), m.top_z(w));
    let mut zs = vec![lo, hi];
    zs.extend(s.knots().into_iter().filter(|k| *k > lo && *k < hi));
    zs.into_iter().map(|z| s.shifts(z)).map(|(de, di)| de.abs().max(di.abs())).fold(0.0, f64::max)
}

/// Validate a wall's face controls and variable layer thickness against its type and levels.
/// A desktop grip can pass a candidate wall here before committing it to the model.
pub fn check(m: &Model, who: &str, w: &Wall) -> Result<(), String> {
    check_fields(m, who, w).map(|_| ())
}

pub(super) fn check_fields(m: &Model, who: &str, w: &Wall) -> Result<[Option<PointField>; 2], String> {
    if w.shape.is_empty() {
        return Ok([None, None]);
    }
    // A shaped face, and a slant or an edited profile, are two ways of shaping a wall that don't combine yet.
    if w.slant != 0.0 || !w.profile.is_empty() {
        let shape = if w.shape.has_points() { "shaped" } else { "battered" };
        let what = if w.slant != 0.0 { "is slanted" } else { "has an edited profile" };
        return Err(format!(
            "{who} has a {shape} face and {what}, which don't go together yet: reset the face shape (`reset_wall_shape`), or make it upright with its plain profile (`modify {{id, slant: 0, profile: []}}`)"
        ));
    }
    let mut fields = [None, None];
    for (i, face) in [Face::Exterior, Face::Interior].into_iter().enumerate() {
        let valid = match w.shape.face(face) {
            Some(FaceShape::Batter(b)) => b.check(),
            Some(f @ (FaceShape::Points(s) | FaceShape::Smooth(s))) => {
                if let Some(why) = points_error(m, w, face) {
                    Err(why.to_string())
                } else {
                    super::shape_points::check_shape(face_outline(m, w), s, f.is_smooth()).map(|f| fields[i] = Some(f))
                }
            }
            None => Ok(()),
        };
        valid.map_err(|e| format!("{who}: its {} face: {e}", face.name()))?;
    }
    let s = Shaper::with_fields(m, w, fields);
    let layers = m.type_layers("wall", &w.type_name);
    let (a, b) = (s.bounds.get(s.var).copied().unwrap_or(0.0), s.bounds.get(s.var + 1).copied().unwrap_or(0.0));
    let thick = a - b;
    if w.shape.has_points() {
        let (min, _, _) = s.thickness(thick);
        if min < -1e-6 {
            return Err(format!(
                "{who}: its variable layer {} would be {min:.1} mm thick: adjust the face offsets or thicken the layer",
                s.var + 1
            ));
        }
        return Ok(s.fields);
    }
    let (lo, hi) = (m.base_z(w), m.top_z(w));
    let mut zs = vec![lo, hi];
    zs.extend(s.knots().into_iter().filter(|k| *k > lo && *k < hi));
    for z in zs {
        let (de, di) = s.shifts(z);
        let left = thick + de + di;
        if left < -1e-6 {
            let what = match layers.get(s.var) {
                Some(l) => format!("its layer {} ({} mm)", s.var + 1, l.thickness),
                None => format!("it ({thick} mm)"),
            };
            return Err(format!(
                "{who}: its faces' batter leaves {what} {:.1} mm thick {:.0} mm over its base: lessen the batter or thicken the wall",
                left,
                z - s.base
            ));
        }
    }
    Ok(s.fields)
}
