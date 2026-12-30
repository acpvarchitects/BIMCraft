//! Sweeps, as Revit's Sweep with a loaded profile: a profile carried along a path, square to it, mitred where the path turns.
//! The profile's x runs across the path and its y up it, the path's up being the Z of the points it runs through: points
//! oriented to their host (a node of a divided surface) have the surface's normal there, so a frame swept round a panel stands
//! square to the surface under it. Profiles are loaded into the family ([`LoadedProfile`], `Definition::profiles`): typed as
//! outlines, or taken from the steel sections' catalogue (`profiles.rs`), as Revit loads a profile family into a family.
//! Detail: [adaptive families](../../../../docs/areas/adaptive-families.md#sweeps).

use std::f64::consts::{FRAC_PI_2, PI};

use serde::{Deserialize, Serialize};

use super::chain::JOIN_TOL;
use super::frame::{EPS, fallback, norm, unit};
use super::geometry::{BUDGET, MAX_VERTICES, Mesh, cap};
use crate::geom::{self, P2};
use crate::view3d::{P3, add, cross, dot, mul, sub};

/// The most profiles a family has loaded.
pub const MAX_PROFILES: usize = 32;

/// The most points a profile has, all its loops together: its check compares each of their edges with every other.
const MAX_PROFILE_POINTS: usize = 512;

/// How far from the path's own way a point's Z must be to say which way is up there: the length of the part of it square
/// to the path, as a share of its own (about six degrees off the path and nearer don't say).
const SQUARE_ENOUGH: f64 = 0.1;

/// The most loops a profile has: its outline and its holes.
const MAX_RINGS: usize = 16;

/// The most points a profile's loop has.
const MAX_RING_POINTS: usize = 256;

/// How far out a profile's points may be, mm.
const MAX_SIZE: f64 = 1.0e6;

/// The sharpest turn a path is mitred at: the cosine of half of it, so a turn of up to about 157 degrees.
const MITRE_MIN: f64 = 0.2;

/// A profile loaded into an adaptive family, for its sweeps: its loops in its own plane, mm, x across the path and y up it,
/// the path running through its origin square to it. In a command it is `{"name", "rings"}`, its outline (and any holes after
/// it) as lists of [x, y], or `{"name", "section"}`, a section of the steel catalogue by its name (`IPE 100`), whose
/// outline it takes; a file holds the outline either way, as a family holds a copy of a profile loaded into it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "ProfileIn")]
pub struct LoadedProfile {
    pub name: String,
    pub rings: Vec<Vec<[f64; 2]>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileIn {
    name: String,
    #[serde(default)]
    rings: Option<Vec<Vec<[f64; 2]>>>,
    #[serde(default)]
    section: Option<String>,
}

impl TryFrom<ProfileIn> for LoadedProfile {
    type Error = String;
    fn try_from(p: ProfileIn) -> Result<Self, String> {
        match (p.rings, p.section) {
            (Some(rings), None) => Ok(LoadedProfile { name: p.name, rings }),
            (None, Some(section)) => section_profile(&p.name, &section),
            _ => Err(format!(
                "profile `{}` has `rings` (its outline, then any holes, as lists of [x, y] in mm) or `section` (a section of the \
                 steel catalogue, as IPE 100), one of the two",
                p.name
            )),
        }
    }
}

/// Section `section` of the steel catalogue (IPE, HEA, HEB) as a profile named `name`: its outline as the catalogue draws it,
/// its middle at the origin, x across its width and y up its depth.
pub fn section_profile(name: &str, section: &str) -> Result<LoadedProfile, String> {
    let (width, depth, profile) = crate::profiles::catalogue(section)
        .ok_or_else(|| format!("`{section}` is no section of the steel catalogue (IPE, HEA, HEB, as IPE 100)"))?;
    let rings = profile.rings(width, depth).into_iter().map(|r| r.into_iter().map(|q| [q.0, q.1]).collect()).collect();
    Ok(LoadedProfile { name: name.into(), rings })
}

/// Loops `rings` as plan points.
fn loops(rings: &[Vec<[f64; 2]>]) -> Vec<Vec<P2>> {
    rings.iter().map(|r| r.iter().map(|q| P2(q[0], q[1])).collect()).collect()
}

impl LoadedProfile {
    /// The rules for a profile: a name, and one to [`MAX_RINGS`] loops of three to [`MAX_RING_POINTS`] points each and
    /// [`MAX_PROFILE_POINTS`] in all, in range, each enclosing an area and crossing neither itself nor another, the loop of the
    /// most area its outline and the others holes inside it, none inside another.
    pub fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() || self.name.chars().count() > 128 {
            return Err("A loaded profile needs a name, of at most 128 characters".into());
        }
        check_rings(&format!("Profile `{}`", self.name), &self.rings)
    }
}

/// The rules of [`LoadedProfile::check`] for loops `rings`, the messages naming them as `who`.
fn check_rings(who: &str, rings: &[Vec<[f64; 2]>]) -> Result<(), String> {
    if rings.is_empty() || rings.len() > MAX_RINGS {
        return Err(format!("{who} has {} loops: give it its outline, and at most {} holes", rings.len(), MAX_RINGS - 1));
    }
    for ring in rings {
        if ring.len() < 3 || ring.len() > MAX_RING_POINTS {
            return Err(format!("{who} has a loop of {} points: give each loop 3 to {MAX_RING_POINTS}", ring.len()));
        }
        if ring.iter().flatten().any(|v| !v.is_finite() || v.abs() > MAX_SIZE) {
            return Err(format!("{who} has a point that is not a number or is more than {MAX_SIZE} mm out"));
        }
    }
    let points: usize = rings.iter().map(Vec::len).sum();
    if points > MAX_PROFILE_POINTS {
        return Err(format!("{who} has {points} points in its loops: give it at most {MAX_PROFILE_POINTS}"));
    }
    let loops = loops(rings);
    for l in &loops {
        if geom::area(l).abs() < 1e-6 {
            return Err(format!("{who} has a loop that encloses no area"));
        }
    }
    let edges: Vec<(usize, usize, P2, P2)> =
        loops.iter().enumerate().flat_map(|(r, l)| (0..l.len()).map(move |i| (r, i, l[i], l[(i + 1) % l.len()]))).collect();
    for (k, &(r, i, a, b)) in edges.iter().enumerate() {
        for &(s, j, c, d) in &edges[k + 1..] {
            let n = loops[r].len();
            let neighbours = r == s && (j == (i + 1) % n || i == (j + 1) % n);
            if !neighbours && segments_meet(a, b, c, d) {
                return Err(format!("{who}'s loops cross or touch: give it an outline and holes that stay apart"));
            }
        }
    }
    // Apart, a loop is inside another where any of its points is: each must be inside the outline and no other.
    let outer = (0..loops.len()).max_by(|a, b| geom::area(&loops[*a]).abs().total_cmp(&geom::area(&loops[*b]).abs()));
    for (k, l) in loops.iter().enumerate() {
        let (Some(o), Some(&p)) = (outer, l.first()) else { continue };
        if k != o && (!geom::contains(&loops[o], p) || loops.iter().enumerate().any(|(j, h)| j != o && j != k && geom::contains(h, p))) {
            return Err(format!(
                "{who} has a loop that is no hole in its outline: give it one outline, its loop of the most area, and holes \
                 inside it, none inside another"
            ));
        }
    }
    Ok(())
}

/// Whether segments a–b and c–d share a point.
fn segments_meet(a: P2, b: P2, c: P2, d: P2) -> bool {
    let side = |p: P2, q: P2, r: P2| (q - p).cross(r - p);
    let (d1, d2, d3, d4) = (side(a, b, c), side(a, b, d), side(c, d, a), side(c, d, b));
    if ((d1 > 0. && d2 < 0.) || (d1 < 0. && d2 > 0.)) && ((d3 > 0. && d4 < 0.) || (d3 < 0. && d4 > 0.)) {
        return true;
    }
    let tol = 1e-9;
    geom::dist_to_segment(c, a, b) < tol
        || geom::dist_to_segment(d, a, b) < tol
        || geom::dist_to_segment(a, c, d) < tol
        || geom::dist_to_segment(b, c, d) < tol
}

/// Where a sweep stands its profile at a station of its path: the station's point, the way the path runs there (halfway round a
/// turn), the profile's x across the path and its y up it, and at a turn the way across the turn and how much wider the profile
/// is there.
#[derive(Clone, Copy, Debug)]
pub(super) struct Axes {
    pub origin: P3,
    pub along: P3,
    pub x: P3,
    pub y: P3,
    turn: Option<P3>,
    wider: f64,
}

impl Axes {
    /// Profile point `q` where this station puts it: stretched across a turn, so the two pieces meet as a mitre.
    pub(super) fn place(&self, q: P2) -> P3 {
        let p = add(add(self.origin, mul(self.x, q.0)), mul(self.y, q.1));
        match self.turn {
            Some(b) => add(p, mul(b, dot(sub(p, self.origin), b) * (self.wider - 1.))),
            None => p,
        }
    }
}

/// The axes a sweep along a path through `stations` (each a point and the up there), round to the first again when `closed`,
/// stands its profile in at each station: square to the path (halfway round a turn, widened across the turn so the two pieces
/// meet as a mitre), its y along the up laid square to the path ([`ups`]) and its x across, x = y × along.
pub(super) fn axes(stations: &[(P3, P3)], closed: bool) -> Result<Vec<Axes>, String> {
    axes_named(stations, closed, None)
}

/// As [`axes`], the path's faults said of `rail` (as "The swept blend's rail") and the point where each is, when it is given;
/// else of "A sweep's path", as [`axes`] says them.
pub(super) fn axes_named(stations: &[(P3, P3)], closed: bool, rail: Option<&str>) -> Result<Vec<Axes>, String> {
    let n = stations.len();
    if n < 2 || (closed && n < 3) {
        return Err("A sweep's path needs two points, or three when it is closed".into());
    }
    let fault = |what: &str, k: usize| match rail {
        Some(rail) => format!("{rail} {what} at {}", super::chain::place(stations[k].0)),
        None => format!("A sweep's path {what}"),
    };
    // Each station's origin, the way the path runs there (halfway round a turn), the way across the turn and how much wider
    // the profile is there.
    let mut runs: Vec<(P3, P3, Option<P3>, f64)> = Vec::with_capacity(n);
    for k in 0..n {
        let p = stations[k].0;
        let prev = if k > 0 { Some(k - 1) } else { closed.then_some(n - 1) };
        let next = if k + 1 < n { Some(k + 1) } else { closed.then_some(0) };
        let towards = |q: usize| unit(sub(p, stations[q].0)).map_err(|_| fault("has a zero-length segment", k));
        let d0 = prev.map(towards).transpose()?;
        let d1 = next.map(|q| towards(q).map(|d| mul(d, -1.))).transpose()?;
        let (along, across_turn, wider) = match (d0, d1) {
            (Some(a), Some(b)) => {
                let along = unit(add(a, b)).map_err(|_| fault("turns back on itself", k))?;
                let c = dot(a, along);
                if c < MITRE_MIN {
                    return Err(format!("{}: keep each turn under about 157 degrees", fault("turns too sharply to be mitred", k)));
                }
                (along, unit(sub(b, a)).ok(), 1. / c)
            }
            (Some(a), None) | (None, Some(a)) => (a, None, 1.),
            (None, None) => return Err("A sweep's path needs two points".into()),
        };
        runs.push((p, along, across_turn, wider));
    }
    let points: Vec<P3> = runs.iter().map(|r| r.0).collect();
    let alongs: Vec<P3> = runs.iter().map(|r| r.1).collect();
    // The up each station's point gives, laid square to the path there, where its Z isn't too near the path's own way to say.
    let given: Vec<Option<P3>> = (0..n)
        .map(|k| {
            let (z, along) = (stations[k].1, alongs[k]);
            let up = sub(z, mul(along, dot(z, along)));
            if norm(up) > SQUARE_ENOUGH * norm(z) { unit(up).ok() } else { None }
        })
        .collect();
    let ups = ups(&points, &alongs, &given, closed);
    Ok(runs
        .iter()
        .zip(&ups)
        .map(|(&(origin, along, turn, wider), &up)| Axes { origin, along, x: cross(up, along), y: up, turn, wider })
        .collect())
}

/// The solid profile `rings` (an outline, then holes) makes carried along a path through `stations` (each a point and the up
/// there), round to the first again when `closed`. At each station the profile stands square to the path (halfway round a
/// turn, widened across the turn so the two pieces meet as a mitre), its y along the up laid square to the path and its x
/// across, x = y × along ([`axes`]); an open path's ends are capped. Its vertices are each loop's points station by station.
pub fn sweep(stations: &[(P3, P3)], closed: bool, rings: &[Vec<[f64; 2]>]) -> Result<Mesh, String> {
    let n = stations.len();
    if n < 2 || (closed && n < 3) {
        return Err("A sweep's path needs two points, or three when it is closed".into());
    }
    if n * rings.iter().map(Vec::len).sum::<usize>() > MAX_VERTICES {
        return Err(BUDGET.into());
    }
    let mut loops = loops(rings);
    let Some(outer) = (0..loops.len()).max_by(|a, b| geom::area(&loops[*a]).abs().total_cmp(&geom::area(&loops[*b]).abs())) else {
        return Err("A sweep's profile has no outline".into());
    };
    // The outline counter-clockwise and its holes clockwise, so every face looks out of the solid.
    for (k, l) in loops.iter_mut().enumerate() {
        if (geom::area(l) > 0.) != (k == outer) {
            l.reverse();
        }
    }
    if !closed && loops.len() > 1 {
        return Err("An open path can't carry a profile with holes yet: close the path, or load a profile without holes".into());
    }
    let axes = axes(stations, closed)?;
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    for l in &loops {
        let (base, m) = (vertices.len(), l.len());
        for a in &axes {
            vertices.extend(l.iter().map(|q| a.place(*q)));
        }
        let at = |k: usize, j: usize| base + k * m + j;
        for k in 0..if closed { n } else { n - 1 } {
            let k2 = (k + 1) % n;
            for j in 0..m {
                let j2 = (j + 1) % m;
                faces.push([at(k, j), at(k, j2), at(k2, j2)]);
                faces.push([at(k, j), at(k2, j2), at(k2, j)]);
            }
        }
        if !closed {
            // Each end capped, looking back along the path at its start and on along it at its end.
            for (k, out) in [(0, -1.), (n - 1, 1.)] {
                let ring: Vec<P3> = (0..m).map(|j| vertices[at(k, j)]).collect();
                let mut tris = cap(&ring)?;
                let along = if k == 0 { sub(stations[1].0, stations[0].0) } else { sub(stations[n - 1].0, stations[n - 2].0) };
                let normal = tris.iter().fold([0.; 3], |s, [a, b, c]| add(s, cross(sub(ring[*b], ring[*a]), sub(ring[*c], ring[*a]))));
                if dot(normal, along) * out < 0. {
                    tris.iter_mut().for_each(|t| t.swap(1, 2));
                }
                faces.extend(tris.into_iter().map(|t| t.map(|j| at(k, j))));
            }
        }
    }
    Mesh { vertices, faces, closed: true }.checked()
}

/// The surface an open profile, `line` (its points [x, y] as a profile's), makes carried along a path through `stations`, round
/// to the first again when `closed`, standing at each station as [`sweep`] stands a profile: two triangles between each two of
/// its points from each station to the next, and no caps.
pub fn sweep_open(stations: &[(P3, P3)], closed: bool, line: &[[f64; 2]]) -> Result<Mesh, String> {
    let (n, m) = (stations.len(), line.len());
    if n < 2 || (closed && n < 3) {
        return Err("A sweep's path needs two points, or three when it is closed".into());
    }
    if m < 2 {
        return Err("An open section needs two points".into());
    }
    if n * m > MAX_VERTICES {
        return Err(BUDGET.into());
    }
    let axes = axes(stations, closed)?;
    let vertices: Vec<P3> = axes.iter().flat_map(|a| line.iter().map(|q| a.place(P2(q[0], q[1])))).collect();
    let at = |k: usize, j: usize| k * m + j;
    let mut faces = Vec::new();
    for k in 0..if closed { n } else { n - 1 } {
        let k2 = (k + 1) % n;
        for j in 0..m - 1 {
            faces.push([at(k, j), at(k, j + 1), at(k2, j + 1)]);
            faces.push([at(k, j), at(k2, j + 1), at(k2, j)]);
        }
    }
    Mesh { vertices, faces, closed: false }.checked()
}

/// How far off square to its rail a section drawn in the family may be: how far its points spread along the rail, as a share
/// of its size across it (about three degrees).
const SQUARE_TOL: f64 = 0.05;

/// How much wider a mitre is than its profile where a path turns little: a turn of 30 degrees, 1 / cos 15°.
const GENTLE: f64 = 1.0353;

/// Where a section drawn in the family is read ([`section_of`]): the point of the station of the path whose axes it is read in
/// (the nearer end of its piece), and the axes, its x across the path and its y up it, square to the piece of the path it is
/// drawn square to; that piece, the way it runs, and the section's foot on it: the point of the piece nearest the section's
/// middle, `t` of the way along it (0 to 1).
#[derive(Clone, Copy, Debug)]
pub(super) struct Reading {
    pub origin: P3,
    pub x: P3,
    pub y: P3,
    pub piece: usize,
    pub way: P3,
    pub t: f64,
    pub foot: P3,
}

impl Reading {
    /// Section point `q` where these axes put it: on the plane through `origin` square to the piece it was read on. The
    /// section's points [across, up] are the same from the station and from its foot, both on the piece, so with `origin` its
    /// foot it is where it was drawn; with `origin` the station's point, moved along the piece to the station.
    pub(super) fn place(&self, q: P2) -> P3 {
        add(add(self.origin, mul(self.x, q.0)), mul(self.y, q.1))
    }
}

/// Section `points`, drawn in the family (a loop, or an open line when not `closed`), as the profile of a sweep along a path
/// through `stations` (round to the first when `closed_path`): its points [x across, y up] in the axes the sweep stands its
/// profile in where the path comes nearest the section's middle. On a piece of the path that is the nearer end's station, its
/// up carried onto the way the piece runs ([`carry`]), as the piece sees its ends, so a section drawn anywhere along a straight
/// piece reads the same; at a turn of the path, the piece of the two meeting there that it is square to. Refused when it isn't
/// drawn square to the path there, or breaks a profile's rules (a loop of 3 to
/// [`MAX_RING_POINTS`] points enclosing an area and not crossing itself; a line of 2 to as many that doesn't cross itself).
pub(super) fn section(stations: &[(P3, P3)], closed_path: bool, points: &[P3], closed: bool) -> Result<Vec<[f64; 2]>, String> {
    section_of("The section", stations, closed_path, points, closed).map(|(drawn, _)| drawn)
}

/// As [`section`], the messages naming the section as `who`, with where it was read: the station whose axes it is read in, the
/// axes, and its foot on the path.
pub(super) fn section_of(
    who: &str,
    stations: &[(P3, P3)],
    closed_path: bool,
    points: &[P3],
    closed: bool,
) -> Result<(Vec<[f64; 2]>, Reading), String> {
    drawn_with(who, points, closed)?;
    let axes = axes(stations, closed_path)?;
    let n = stations.len();
    let middle = middle_of(points);
    // Each piece of the path, how far along it the point nearest the section's middle is, and how far that is from the middle.
    let pieces: Vec<(usize, f64, f64)> = (0..if closed_path { n } else { n - 1 })
        .map(|k| {
            let (a, b) = (stations[k].0, stations[(k + 1) % n].0);
            let ab = sub(b, a);
            let length = dot(ab, ab);
            let t = if length > 0. { (dot(sub(middle, a), ab) / length).clamp(0., 1.) } else { 0. };
            (k, t, norm(sub(middle, add(a, mul(ab, t)))))
        })
        .collect();
    let Some(closest) = pieces.iter().map(|p| p.2).min_by(f64::total_cmp) else {
        return Err("A sweep's path needs two points".into());
    };
    // The nearest piece; near a turn of the path, the pieces that pass within the section's own reach of its middle, nearest first,
    // and of those the first the section is square to. So a section drawn at a turn may face either way, and a border drawn inside
    // a corner, its middle on the other leg, is read on the leg it is square to.
    let reach = points.iter().map(|p| norm(sub(*p, middle))).fold(0., f64::max);
    let mut near: Vec<(usize, f64, f64)> = pieces.into_iter().filter(|p| p.2 <= closest + JOIN_TOL.max(reach)).collect();
    near.sort_by(|a, b| a.2.total_cmp(&b.2));
    let mut why = None;
    let mut found = None;
    for (k, t, _) in near {
        match read_on(who, stations, &axes, points, k, t) {
            Ok(d) => {
                found = Some(d);
                break;
            }
            Err(e) => {
                why.get_or_insert(e);
            }
        }
    }
    let (drawn, reading) = match (found, why) {
        (Some(d), _) => d,
        (None, Some(e)) => return Err(e),
        (None, None) => return Err("A sweep's path needs two points".into()),
    };
    profile_rules(who, &drawn, closed)?;
    Ok((drawn, reading))
}

/// As [`section_of`], read on piece `k` of the path, `t` along it (0 to 1), whichever piece the section is nearest: a section at
/// a turn of the path read on the piece it is meant to stand square to. Refused when it isn't square to that piece.
pub(super) fn section_on(
    who: &str,
    stations: &[(P3, P3)],
    closed_path: bool,
    points: &[P3],
    closed: bool,
    k: usize,
    t: f64,
) -> Result<(Vec<[f64; 2]>, Reading), String> {
    drawn_with(who, points, closed)?;
    let axes = axes(stations, closed_path)?;
    if k >= if closed_path { stations.len() } else { stations.len() - 1 } {
        return Err(format!("{who} is read on a piece the path doesn't have"));
    }
    let (drawn, reading) = read_on(who, stations, &axes, points, k, t.clamp(0., 1.))?;
    profile_rules(who, &drawn, closed)?;
    Ok((drawn, reading))
}

/// The middle of `points` (at least one): the mean of them.
pub(super) fn middle_of(points: &[P3]) -> P3 {
    mul(points.iter().copied().fold([0.; 3], add), 1. / points.len().max(1) as f64)
}

/// Whether a section named `who` is drawn with points enough and not too many (a loop when `closed`, else a line), all numbers.
fn drawn_with(who: &str, points: &[P3], closed: bool) -> Result<(), String> {
    let least = if closed { 3 } else { 2 };
    if points.len() > MAX_RING_POINTS {
        return Err(format!(
            "{who} is drawn with {} points, and a sweep's section has at most {MAX_RING_POINTS}: draw it with fewer curves, or \
             simpler ones",
            points.len()
        ));
    }
    if points.len() < least {
        return Err(format!("{who} has {} points: draw it with {least} or more", points.len()));
    }
    if points.iter().flatten().any(|v| !v.is_finite()) {
        return Err(format!("{who} has a point that is not a number"));
    }
    Ok(())
}

/// Section `points` read on piece `k` of a path through `stations` (`axes` its sweep's), `t` along it: in the axes of the
/// station at the piece's nearer end, its up carried onto the way the piece runs ([`carry`]), as the piece sees its ends, so a
/// section drawn anywhere along a straight piece reads the same. Its points [across, up] and where it was read, its foot `t`
/// along the piece, when it is square to the piece; else why not.
fn read_on(who: &str, stations: &[(P3, P3)], axes: &[Axes], points: &[P3], k: usize, t: f64) -> Result<(Vec<[f64; 2]>, Reading), String> {
    let n = stations.len();
    let station = if t <= 0.5 { k } else { (k + 1) % n };
    let (Some(here), Some(a), Some(b)) = (axes.get(station), stations.get(k), stations.get((k + 1) % n)) else {
        return Err("A sweep's path needs two points".into());
    };
    let (a, b) = (a.0, b.0);
    let foot = add(a, mul(sub(b, a), t));
    let way = unit(sub(b, a)).unwrap_or(here.along);
    // Its points in axes square to `way`, their up `y`; how far they spread along it; and their size across it.
    let read = |way: P3, y: P3| {
        let x = cross(y, way);
        let mut drawn = Vec::with_capacity(points.len());
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in points {
            let r = sub(*p, here.origin);
            drawn.push([dot(r, x), dot(r, y)]);
            let h = dot(r, way);
            (low, high) = (low.min(h), high.max(h));
        }
        let (lo, hi) = drawn.iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), q| {
            ([lo[0].min(q[0]), lo[1].min(q[1])], [hi[0].max(q[0]), hi[1].max(q[1])])
        });
        (drawn, high - low, (hi[0] - lo[0]).hypot(hi[1] - lo[1]))
    };
    let square = |spread: f64, size: f64| size.is_finite() && spread.is_finite() && size > EPS && spread <= SQUARE_TOL * size;
    let y = carry(here.y, here.along, way);
    let (drawn, spread, size) = read(way, y);
    if !square(spread, size) && here.wider <= GENTLE && norm(sub(foot, here.origin)) <= JOIN_TOL {
        // Where the path turns little, as a curve does from piece to piece, a section at a station may be square to the way the
        // path runs through it, halfway round the turn, rather than to either piece: where a tight curve's pieces turn most,
        // that is what square to the curve is.
        let (drawn, spread, size) = read(here.along, here.y);
        if square(spread, size) {
            return Ok((drawn, Reading { origin: here.origin, x: here.x, y: here.y, piece: k, way: here.along, t, foot }));
        }
    }
    if !square(spread, size) {
        return Err(format!(
            "{who} isn't square to the rail where it is drawn: its points spread {} mm along the rail, across a size of {} mm. \
             Draw it on a plane square to the rail",
            round(spread),
            round(size)
        ));
    }
    Ok((drawn, Reading { origin: here.origin, x: cross(y, way), y, piece: k, way, t, foot }))
}

/// A profile's rules for section `drawn`, named `who`: a loop's ([`check_rings`]) when `closed`, else a line's of points in
/// range, of no segment of no length, that doesn't cross itself.
fn profile_rules(who: &str, drawn: &[[f64; 2]], closed: bool) -> Result<(), String> {
    if closed {
        return check_rings(who, &[drawn.to_vec()]);
    }
    if drawn.iter().flatten().any(|v| v.abs() > MAX_SIZE) {
        return Err(format!("{who} has a point more than {MAX_SIZE} mm from the rail"));
    }
    let segments: Vec<(P2, P2)> = drawn.windows(2).map(|w| (P2(w[0][0], w[0][1]), P2(w[1][0], w[1][1]))).collect();
    for (i, &(a, b)) in segments.iter().enumerate() {
        if (b - a).length() < EPS {
            return Err(format!("{who} has a segment of no length seen along the rail"));
        }
        for &(c, d) in segments.iter().skip(i + 2) {
            if segments_meet(a, b, c, d) {
                return Err(format!("{who} crosses itself: draw it as a line that doesn't"));
            }
        }
    }
    Ok(())
}

/// A length for a message, to the tenth of a millimetre.
fn round(v: f64) -> String {
    format!("{v:.1}")
}

/// Each station's up, for a path through `points` running `alongs` (of unit length) there: the up its point gives (`given`)
/// where it gives one, turned over where it faces away from the up carried from the station before, so the profile doesn't turn
/// over along a piece of the path. An up is carried as the piece between two stations sees its ends, to the way the piece runs
/// and on to the way the path runs at the other station: seen along the piece, each end section is the profile turned to the up
/// carried so, so the turn from the up carried into a station to its own is the twist that piece of the solid has. Round a
/// closed path one stretch may have to turn the profile over: carrying is odd, so whether an odd or an even number of pieces
/// turn it over doesn't depend on which given ups are turned, and when it's odd the turn over goes on the stretch between two
/// stations whose up is fixed where its pieces twist least once the twist is spread, every up from its end round to the first
/// station that gives one turned over. Where a point's Z runs with the path, the up is carried, then turned about the path
/// towards the next station that gives one: by what the carried up is off there, times the share of the way between the two
/// that the station has come, so a twist is spread along the path, each piece taking its share of it by its length, rather than
/// taken in the piece into that station; so is the turn the up comes back with round a closed path that gives none. Before an
/// open path's first station that gives one and after its last, the up is only carried. With none given, the first station's up
/// is the one [`fallback`] picks.
pub(super) fn ups(points: &[P3], alongs: &[P3], given: &[Option<P3>], closed: bool) -> Vec<P3> {
    let n = alongs.len().min(points.len()).min(given.len());
    let given = &given[..n];
    let (anchor, first) = match given.iter().enumerate().find_map(|(k, g)| g.map(|g| (k, g))) {
        Some(found) => found,
        None => (0, unit(fallback(alongs.first().copied().unwrap_or([0., 0., 1.]))).unwrap_or([1., 0., 0.])),
    };
    let mut ups = vec![first; n];
    if n < 2 {
        return ups;
    }
    // The way piece `k` runs, from station `k` on to the next (round from the last to the first when closed), whichever way it
    // is walked; none where it has no length.
    let pieces: Vec<Option<P3>> = (0..n).map(|k| unit(sub(points[(k + 1) % n], points[k])).ok()).collect();
    // `up` at station `from` carried to station `to` by piece `k` between them, as the piece sees its two ends: by the least
    // turn from the way the path runs at `from` to the way the piece runs, then by the least turn on to the way it runs at
    // `to`. A least turn takes the way it starts from to the way it ends at, so an up turned about the first way comes out
    // turned as much about the second: carrying keeps a twist about the path, which the spread below relies on. Where the
    // piece has no length, straight from the one way to the other.
    let across = |up: P3, from: usize, to: usize, k: usize| match pieces[k] {
        Some(d) => carry(carry(up, alongs[from], d), d, alongs[to]),
        None => carry(up, alongs[from], alongs[to]),
    };
    // The station `w` steps on from the anchor, and how many steps there are: round to the anchor again when closed, else to
    // the path's end.
    let at = |w: usize| (anchor + w) % n;
    let end = if closed { n } else { n - anchor };
    // The up carried into the station `w` steps on, from the one before it; and the turn about the path from that up to the
    // station's own, the twist the piece between them has.
    let carried = |ups: &[P3], w: usize| across(ups[at(w - 1)], at(w - 1), at(w), at(w - 1));
    let off = |ups: &[P3], w: usize| turn(carried(ups, w), ups[at(w)], alongs[at(w)]);
    let next = |up: P3, to: usize| match given[to] {
        Some(g) if dot(g, up) < 0. => mul(g, -1.),
        Some(g) => g,
        None => up,
    };
    // On from the anchor (round to the station before it when closed), then back from it to the start of an open path, each
    // piece walked back still seen running on along the path.
    for w in 1..end {
        ups[at(w)] = next(carried(&ups, w), at(w));
    }
    if !closed {
        for k in (0..anchor).rev() {
            ups[k] = next(across(ups[k + 1], k + 1, k, k), k);
        }
    }
    // The stretches between two stations whose up is fixed (the anchor, each that gives one, and the anchor again round a
    // closed path), each as the steps to its two ends, its length and its longest piece's. The stations between take the up
    // carried to them, so a stretch twists as much as its last piece does.
    let fixed = |w: usize| if w < end { given[at(w)].is_some() } else { closed };
    let length = |w: usize| norm(sub(points[at(w)], points[at(w - 1)]));
    let mut stretches = Vec::new();
    let mut start = (closed || fixed(0)).then_some(0);
    for w in (1..=end).filter(|w| fixed(*w)) {
        if let Some(a) = start {
            let (whole, longest) = (a + 1..=w).fold((0., 0.), |(whole, longest): (f64, f64), k| {
                let l = length(k);
                (whole + l, longest.max(l))
            });
            stretches.push((a, w, whole, longest));
        }
        start = Some(w);
    }
    if closed {
        // Every stretch but the last, back into the anchor, twists at most a quarter turn; when the last twists more, the ups go
        // round an odd number of times and one stretch has to turn the profile over. The spread below shares a stretch's twist
        // T between its pieces by their length, so its longest piece, l of its length L, twists |T| l / L: what leaving the
        // turn over on the last stretch costs. Moved onto a stretch that ends at a station giving an up, every up from there on
        // turned over, it costs that stretch (pi - |T|) l / L, and leaves the last stretch less than a quarter turn. It goes
        // where it costs least, which is also where the worst piece round the loop twists least, since every stretch twists
        // less without the turn over than with it.
        let costs: Vec<(usize, f64, f64)> = stretches
            .iter()
            .map(|&(_, w, whole, longest)| (w, off(&ups, w).abs(), if whole > EPS { longest / whole } else { 1. }))
            .collect();
        if let Some(&(_, back, share)) = costs.last().filter(|c| c.1 > FRAC_PI_2) {
            let (mut over, mut least) = (n, back * share);
            for &(w, twisted, part) in &costs {
                if w < n && (PI - twisted) * part < least {
                    (over, least) = (w, (PI - twisted) * part);
                }
            }
            for w in over..n {
                ups[at(w)] = mul(ups[at(w)], -1.);
            }
        }
    }
    // Between two stations whose up is fixed, the up carried into the second is off its own by a turn about the path: each
    // station between takes the share of it that it has come of the way between the two, so, since carrying keeps a twist,
    // each piece twists by its share of the stretch's length.
    for &(a, w, whole, _) in &stretches {
        if w > a + 1 && whole > EPS {
            let twisted = off(&ups, w);
            let mut come = 0.;
            for k in a + 1..w {
                come += length(k);
                ups[at(k)] = twist(ups[at(k)], alongs[at(k)], twisted * come / whole);
            }
        }
    }
    ups
}

/// The turn about `about` (of unit length) that takes `from` to `to`, both square to it, by the right hand: radians, at most a
/// half turn either way.
fn turn(from: P3, to: P3, about: P3) -> f64 {
    dot(cross(from, to), about).atan2(dot(from, to))
}

/// `v` (of unit length, square to `about`) turned `angle` radians about `about`, by the right hand.
fn twist(v: P3, about: P3, angle: f64) -> P3 {
    let (s, c) = angle.sin_cos();
    add(mul(v, c), mul(cross(about, v), s))
}

/// `v` turned by the least turn that takes direction `from` to `to` (both of unit length), laid square to `to`, of unit length.
fn carry(v: P3, from: P3, to: P3) -> P3 {
    let axis = cross(from, to);
    let (s, c) = (norm(axis), dot(from, to));
    let turned = if s < EPS {
        v
    } else {
        // Rodrigues's rotation about the axis square to both, by the angle between them.
        let k = mul(axis, 1. / s);
        add(add(mul(v, c), mul(cross(k, v), s)), mul(k, dot(k, v) * (1. - c)))
    };
    unit(sub(turned, mul(to, dot(turned, to)))).unwrap_or_else(|_| fallback(to))
}
