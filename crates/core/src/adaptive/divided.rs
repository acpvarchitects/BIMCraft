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
//! borders are lines, so `n` by `m` divisions have (n+1)·(m+1) nodes, node (i, j) where u line i crosses v line j. Detail:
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
use crate::view3d::{P3, add, cross, mul, sub};

/// The category of a divided surface, as `Element::category` names it.
pub const CATEGORY: &str = "dividedsurface";

/// The divisions a new grid has each way unless it is told otherwise.
pub const DIVISIONS: u32 = 10;

/// The most divisions a grid has each way: lines closer than that are spread to it.
pub const MAX_DIVISIONS: u32 = 200;

/// The most copies one `repeat` makes.
pub const MAX_REPEAT: usize = 4096;

/// A divided surface: a side face of a mass and the grid laid out on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DividedSurface {
    /// The mass whose face it divides.
    pub mass: Guid,
    /// The face: side face `face` runs from the mass's footprint corner `face` to the next, as `wall_by_face` numbers them.
    pub face: usize,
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

fn divisions() -> u32 {
    DIVISIONS
}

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

/// A divided surface where its mass puts it: its face's corners and where its lines cross the face.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    /// The face's corners: its base's first corner and second, then their twins at its top, the second's first; counter-
    /// clockwise seen from outside the mass.
    pub corners: [P3; 4],
    /// Where its u lines are, as fractions of the way along the face from its first corner: 0 first and 1 last.
    pub u: Vec<f64>,
    /// Where its v lines are, as fractions of the way up the face from its base: 0 first and 1 last.
    pub v: Vec<f64>,
}

impl Grid {
    /// Divided surface `d` where its mass is now; none when the mass or its face is gone.
    pub fn of(m: &Model, d: &DividedSurface) -> Option<Grid> {
        let Some(Element::Mass(ms)) = m.elements.get(d.mass) else { return None };
        let corners = corners(m, ms, d.face)?;
        let across = norm(sub(at(&corners, 1.0, 0.5), at(&corners, 0.0, 0.5)));
        let up = norm(sub(at(&corners, 0.5, 1.0), at(&corners, 0.5, 0.0)));
        Some(Grid { corners, u: stations(d.u, across), v: stations(d.v, up) })
    }

    /// How many nodes it has along the face and up it.
    pub fn size(&self) -> (u32, u32) {
        (count(&self.u), count(&self.v))
    }

    /// Where node (`i`, `j`) is.
    pub fn point(&self, i: u32, j: u32) -> Option<P3> {
        Some(at(&self.corners, *self.u.get(i as usize)?, *self.v.get(j as usize)?))
    }

    /// Node (`i`, `j`) as an adaptive point on it stands: there, its Z square to the face and out of the mass, its X along
    /// the face's v line.
    pub fn node(&self, i: u32, j: u32) -> Option<Frame> {
        frame_at(&self.corners, *self.u.get(i as usize)?, *self.v.get(j as usize)?)
    }

    /// Its lines, each from one border of the face to the other: the u lines from its base up, then the v lines across it.
    pub fn lines(&self) -> Vec<[P3; 2]> {
        let c = &self.corners;
        let ups = self.u.iter().map(|&u| [at(c, u, 0.0), at(c, u, 1.0)]);
        ups.chain(self.v.iter().map(|&v| [at(c, 0.0, v), at(c, 1.0, v)])).collect()
    }

    /// Every node: its u and v numbers and where it is.
    pub fn points(&self) -> Vec<(u32, u32, P3)> {
        let (nu, nv) = self.size();
        (0..nv).flat_map(|j| (0..nu).filter_map(move |i| Some((i, j, self.point(i, j)?)))).collect()
    }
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

/// Side face `face` of mass `ms`: its base's corners, at the mass's base, and their twins at its top (see [`Grid::corners`]).
pub fn corners(m: &Model, ms: &Mass, face: usize) -> Option<[P3; 4]> {
    let (bottom, top) = (ms.footprint(), ms.top_ring());
    let n = bottom.len();
    if face >= n || top.len() != n {
        return None;
    }
    let (z0, z1) = m.span(ms.level, ms.base_offset, ms.top_level, ms.height);
    let (b0, b1, t0, t1) = (bottom[face], bottom[(face + 1) % n], top[face], top[(face + 1) % n]);
    Some([[b0.0, b0.1, z0], [b1.0, b1.1, z0], [t1.0, t1.1, z1], [t0.0, t0.1, z1]])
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
    let n = ms.footprint().len();
    if d.face >= n {
        return Err(format!(
            "{who}: its mass has {n} side faces, numbered 0 to {}, and no face {}: give `face` one of them",
            n.saturating_sub(1),
            d.face
        ));
    }
    // Once: two grids on a face would give a point two nodes where it looks for one.
    let lookup = m.lookup();
    let on_face = lookup
        .referrers(&d.mass)
        .filter(|id| matches!(m.elements.get(*id), Some(Element::DividedSurface(o)) if o.mass == d.mass && o.face == d.face))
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

/// The rules for an adaptive component's points on nodes: each on a node a divided surface has.
pub(crate) fn check_hosts(m: &Model, who: &str, p: &Placement) -> Result<(), String> {
    for (&n, h) in &p.hosts {
        let PointHost::Node { surface, u, v } = *h;
        if n == 0 {
            return Err(format!("{who}: its points are numbered from 1"));
        }
        let Some(Element::DividedSurface(d)) = m.elements.get(surface) else {
            return Err(format!("{who}: its point {n} stands on {surface}, which is no divided surface"));
        };
        // Without its mass's face it has no nodes, and its own rule says why.
        let Some(grid) = Grid::of(m, d) else { continue };
        let (nu, nv) = grid.size();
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
    for (&n, h) in &world.hosts {
        let PointHost::Node { surface, u, v } = *h;
        let Some(Element::DividedSurface(d)) = m.elements.get(surface) else {
            return Err(format!("point {n} is to stand on {surface}, which is no divided surface"));
        };
        let grid = Grid::of(m, d).ok_or_else(|| format!("point {n}: divided surface {surface} is on no face of a mass"))?;
        let (nu, nv) = grid.size();
        let frame = grid.node(u, v).ok_or_else(|| {
            format!("point {n}: divided surface {surface} has no node ({u}, {v}); its nodes run from (0, 0) to ({}, {})", nu.saturating_sub(1), nv.saturating_sub(1))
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
            // A mass stands between its levels.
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
/// on face `n - 2 - f` now, the same face. Its nodes are counted from that face's first corner, so the points on them keep
/// their numbers and face out of the mass as before, along it from the other end.
pub(crate) fn mirrored(m: &mut Model, mass: Guid, n: usize, lookup: &Lookup) {
    let on: Vec<Id> = lookup
        .referrers(&mass)
        .filter(|id| matches!(m.elements.get(*id), Some(Element::DividedSurface(d)) if d.mass == mass && d.face < n))
        .collect();
    for id in on {
        if let Some(Element::DividedSurface(d)) = m.elements.get_mut(id) {
            d.face = (2 * n - 2 - d.face) % n;
        }
    }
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

/// `divide_surface`: a divided surface on each of the side faces of a mass it is given, or on all of them.
pub(crate) fn divide(s: &mut Session, p: &Value) -> Result<Value, String> {
    use crate::commands::{bad, element_id, only, optional_flag};
    let c = "divide_surface";
    only(c, p, &["mass", "faces", "u", "v", "nodes"])?;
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
    let g = m.guid(mass);
    let lookup = m.lookup();
    for id in lookup.rare(CATEGORY) {
        if let Some(Element::DividedSurface(d)) = m.elements.get(id)
            && d.mass == g
            && faces.contains(&d.face)
        {
            return Err(bad(c, format!("face {} of mass {mass} is divided already, by {id}: change that one with `modify`", d.face)));
        }
    }
    let model = s.model_mut();
    let ids: Vec<Id> = faces.into_iter().map(|face| model.insert(Element::DividedSurface(DividedSurface { mass: g, face, u, v, nodes }))).collect();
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
        let world: BTreeMap<u32, Frame> =
            moved.iter().filter_map(|&(n, u, v)| Some((n, grid.node(u, v)?))).collect();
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
