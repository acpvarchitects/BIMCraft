//! Swept blends, as Revit's Swept Blend: two or more closed sections drawn in the family square to one open rail, the form
//! blending from each to the next along it. Each section is read as a sweep reads one drawn in the family
//! ([`sweep::section_of`]): in 2D, in the axes the sweep stands its profile in at the nearer end of the piece of the rail it
//! stands on, and it stands where it is drawn, at its foot (the point of the rail nearest its middle), the rail cut there
//! when that falls between two of its points. The sections are taken in the order of their feet along the rail, the blend
//! running from the first's to the last's. Each is laid counter-clockwise and resampled by its length to as many points as
//! the others, from its seam (where the ray along its x from the middle of its area last leaves it), every corner kept as one
//! of its points, the one nearest its share of the way round; when every section's seam and corners are as many points as
//! the others', each takes the share they have on average, so corners blend into corners and a rectangle into a rectangle
//! has flat sides. Between two sections the ring is blended point by point in 2D by the distance along the rail, and stood at
//! each point of the rail between as a sweep stands its profile, mitred where the rail turns. The end sections, read square
//! to the piece of the rail the blend runs along, stand where they were read and are capped. Detail:
//! [adaptive families](../../../../docs/areas/adaptive-families.md#swept-blends).

use std::f64::consts::TAU;

use super::chain::JOIN_TOL;
use super::frame::{EPS, norm, unit};
use super::geometry::{BUDGET, MAX_VERTICES, Mesh};
use super::sweep::{self, Reading};
use crate::geom::{self, P2};
use crate::view3d::{P3, dot, sub};

/// What a swept blend's messages call its rail.
const RAIL: &str = "The swept blend's rail";

/// The most sections a swept blend blends.
pub(super) const MAX_SECTIONS: usize = 16;

/// The fewest points a swept blend's rings have; they have twice as many as its section of the most corners, in eights.
const LEAST_POINTS: usize = 16;

/// How near a corner, mm, a section's seam may fall and be taken as that corner.
const SNAP: f64 = 1e-6;

/// Why a swept blend of `count` sections is refused.
pub(super) fn section_count(count: usize) -> String {
    format!("A swept blend has 2 to {MAX_SECTIONS} sections, each a closed loop drawn square to its rail, and this one has {count}")
}

/// A section's loop from its seam ([`seam`]): the seam and its corners in turn (the seam first unless it is a corner), how far
/// round the loop each is as a share of its length, and its corners from the first at or after the seam, counter-clockwise.
struct Path {
    points: Vec<P2>,
    shares: Vec<f64>,
    corners: Vec<P2>,
}

/// A section's loop resampled for a blend: its points, from its seam; its corners, as [`Path`] has them; and which of the
/// points each corner is.
struct Rim {
    samples: Vec<P2>,
    corners: Vec<P2>,
    at: Vec<usize>,
}

/// A section read where it stands ([`stand`]): the first curve it is drawn with (for messages), its points as drawn, how it
/// was read (its origin its foot when that falls between two points of the rail), its loop in 2D (counter-clockwise), how far
/// along the rail its foot is, and the station of the rail it stands at, when its foot is one (within [`JOIN_TOL`]).
struct Stand<'a> {
    name: &'a str,
    points: &'a [P3],
    at: Reading,
    ring: Vec<P2>,
    along: f64,
    station: Option<usize>,
}

/// How a ring of a blend stands: as a section was read, or as the rail's station stands a sweep's profile.
enum Stood {
    Read(Reading),
    Station(usize),
}

/// The solid that blends from each of `sections` to the next along an open rail through `stations` (each a point and the up
/// there): each section the first curve it is drawn with (for messages) and its points as drawn, a loop. Refused when there
/// are fewer than two or more than [`MAX_SECTIONS`], when the rail can't be swept along, when one isn't square to the rail
/// (an end section, to the piece the blend runs along) or breaks a profile's rules, when one stands beyond the rail, when two
/// stand at one point of the rail, or when the rings would take more than the geometry budget.
pub(super) fn swept_blend(stations: &[(P3, P3)], sections: &[(String, Vec<P3>)]) -> Result<Mesh, String> {
    if !(2..=MAX_SECTIONS).contains(&sections.len()) {
        return Err(section_count(sections.len()));
    }
    let axes = sweep::axes_named(stations, false, Some(RAIL))?;
    // How far along the rail each station is.
    let mut along = Vec::with_capacity(stations.len());
    let mut run = 0.;
    for (k, s) in stations.iter().enumerate() {
        if let Some(before) = k.checked_sub(1).and_then(|b| stations.get(b)) {
            run += norm(sub(s.0, before.0));
        }
        along.push(run);
    }
    // Each section where it stands, in the order they stand along the rail.
    let mut read: Vec<Stand> = Vec::with_capacity(sections.len());
    for (first, points) in sections {
        let who = format!("The section of `{first}`");
        let (drawn, at) = sweep::section_of(&who, stations, false, points, true)?;
        read.push(stand(&who, first, points, &drawn, at, &along, lean(stations, at.piece))?);
    }
    read.sort_by(|a, b| a.along.total_cmp(&b.along));
    if let Some(w) = read.windows(2).find(|w| w[1].along - w[0].along <= JOIN_TOL) {
        return Err(format!(
            "The sections of `{}` and `{}` stand at the same point of the rail: draw them apart along it",
            w[0].name, w[1].name
        ));
    }
    // The end sections square to the piece the blend runs along: where one stands at a turn of the rail, the first is read on
    // the piece after it, and the last on the piece before.
    let n = stations.len();
    let last = read.len() - 1;
    for (i, on) in [(0, true), (last, false)] {
        let Some(s) = read.get_mut(i) else { continue };
        let Some(k) = s.station.filter(|k| *k > 0 && k + 1 < n) else { continue };
        let piece = if on { k } else { k - 1 };
        if s.at.piece == piece {
            continue;
        }
        let who = format!("The section of `{}`", s.name);
        let Ok((drawn, at)) = sweep::section_on(&who, stations, false, s.points, true, piece, if on { 0. } else { 1. }) else {
            let (side, way) = if on { ("before", "on from it") } else { ("after", "into it") };
            return Err(format!(
                "{who} stands at the turn of the rail at {}, square to the rail {side} the turn, and the blend runs {way}: draw it \
                 square to the rail the blend runs along",
                super::chain::place(point_or(stations, k))
            ));
        };
        s.at = at;
        s.ring = ring_of(&drawn);
    }
    let paths: Vec<Path> = read.iter().map(|s| path(&s.ring)).collect();
    // The rings, in order along the rail: each section's, and each station of the rail between two sections, blended between
    // the two by how far along the rail it is between them. Each the first of the two sections it is blended between, how far
    // from that one to the next, and how it stands. A section between two points of the rail stands as it was read, at its foot.
    let mut rings: Vec<(usize, f64, Stood)> = Vec::new();
    for (i, s) in read.iter().enumerate() {
        if let Some(before) = i.checked_sub(1).and_then(|b| read.get(b)) {
            let from = before.station.map_or(before.at.piece + 1, |k| k + 1);
            let to = s.station.unwrap_or(s.at.piece + 1);
            let (a, b) = (before.along, s.along);
            for (k, here) in along.iter().enumerate().take(to).skip(from) {
                let t = if b - a > EPS { ((here - a) / (b - a)).clamp(0., 1.) } else { 0. };
                rings.push((i - 1, t, Stood::Station(k)));
            }
        }
        let stood = match s.station {
            Some(k) if i != 0 && i != last => Stood::Station(k),
            _ => Stood::Read(s.at),
        };
        rings.push(if i == last { (i - 1, 1., stood) } else { (i, 0., stood) });
    }
    let (Some(first), Some(end)) = (read.first(), read.last()) else {
        return Err(section_count(read.len()));
    };
    // Points a ring: twice the most a section's path has, at least [`LEAST_POINTS`], in eights; fewer when the rail's stations
    // would take more than the budget (less the end caps' middles), but never fewer than that path has.
    let most = paths.iter().map(|p| p.points.len()).max().unwrap_or(0);
    let middles = first.ring.len().saturating_sub(2) + end.ring.len().saturating_sub(2);
    let count = ((2 * most).max(LEAST_POINTS).div_ceil(8) * 8).min(MAX_VERTICES.saturating_sub(middles) / rings.len());
    if count < most {
        return Err(format!("{BUDGET}: draw the sections with fewer points, or the rail with fewer"));
    }
    // Paths of as many points share where those fall, on average, so each blends into the same point of the next.
    let shared: Option<Vec<f64>> = paths.iter().all(|p| p.points.len() == most).then(|| {
        (0..most).map(|k| paths.iter().map(|p| p.shares.get(k).copied().unwrap_or(1.)).sum::<f64>() / paths.len() as f64).collect()
    });
    let rims: Vec<Rim> = paths.iter().map(|p| resample(p, shared.as_deref().unwrap_or(&p.shares), count)).collect();
    let mut vertices = Vec::with_capacity(rings.len() * count + middles);
    for (i, t, stood) in &rings {
        let (Some(a), Some(b)) = (rims.get(*i), rims.get(i + 1)) else { continue };
        for (p, q) in a.samples.iter().zip(&b.samples) {
            let blended = *p * (1. - t) + *q * *t;
            vertices.push(match stood {
                Stood::Read(at) => at.place(blended),
                Stood::Station(k) => axes[*k].place(blended),
            });
        }
    }
    let mut faces = Vec::with_capacity(2 * count * (rings.len() + 2));
    for r in 0..rings.len() - 1 {
        for j in 0..count {
            let j2 = (j + 1) % count;
            faces.push([r * count + j, r * count + j2, (r + 1) * count + j2]);
            faces.push([r * count + j, (r + 1) * count + j2, (r + 1) * count + j]);
        }
    }
    // The first section looking back along the rail, the last on along it.
    let ends = [(0, first, false), (rings.len() - 1, end, true)];
    for ((r, s, forward), rim) in ends.into_iter().zip([rims.first(), rims.last()]) {
        let Some(rim) = rim else { continue };
        if !cap(rim, &s.at, r * count, forward, &mut vertices, &mut faces) {
            return Err(format!(
                "The section of `{}` can't be capped: draw it without corners on top of each other or sides that double back",
                s.name
            ));
        }
    }
    Mesh { vertices, faces, closed: true }.checked()
}

/// Section `drawn`, read `at`, named `who` and drawn with `points` (its first curve `name`), where it stands along a rail
/// whose stations are `along` it: at a station when its foot is within [`JOIN_TOL`] of one, else between two, read there, at
/// its foot. Refused when it stands off the rail, past the end of the piece it is read on: all of it more than [`JOIN_TOL`] past.
fn stand<'a>(
    who: &str,
    name: &'a str,
    points: &'a [P3],
    drawn: &[[f64; 2]],
    mut at: Reading,
    along: &[f64],
    lean: f64,
) -> Result<Stand<'a>, String> {
    let (Some(&from), Some(&to)) = (along.get(at.piece), along.get(at.piece + 1)) else {
        return Err(format!("{who} stands on no piece of the rail"));
    };
    let length = to - from;
    let (station, s) = if at.t * length <= JOIN_TOL {
        (Some(at.piece), from)
    } else if (1. - at.t) * length <= JOIN_TOL {
        (Some(at.piece + 1), to)
    } else {
        at.origin = at.foot;
        (None, from + at.t * length)
    };
    // How far its points are from its foot along the piece: the rail reaches it when its foot is within them.
    let (low, high) = points
        .iter()
        .map(|p| dot(sub(*p, at.foot), at.way))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), h| (low.min(h), high.max(h)));
    let beyond = low.max(-high);
    // Square to a curve at its end, a section beside the rail leans off its first piece by half a piece's turn.
    let aside = norm(sub(sweep::middle_of(points), at.foot));
    if beyond > JOIN_TOL + lean * aside {
        return Err(format!(
            "{who} stands {beyond:.1} mm off the rail, past the end of the piece it is square to: draw it on the rail, or the rail \
             on to it"
        ));
    }
    Ok(Stand { name, points, at, ring: ring_of(drawn), along: s, station })
}

/// How far a rail that curves leans off its end piece `piece` at its end, a share of the way: the sine of half the turn into the
/// piece beside it, where that turn is a curve's (30 degrees or less), and a hair over; nothing for a straight rail or a corner.
fn lean(stations: &[(P3, P3)], piece: usize) -> f64 {
    let way = |k: usize| unit(sub(stations.get(k + 1)?.0, stations.get(k)?.0)).ok();
    let beside = if piece == 0 { 1 } else { piece - 1 };
    let (Some(a), Some(b)) = (way(piece), way(beside)) else { return 0. };
    let turn = dot(a, b).clamp(-1., 1.).acos();
    if turn > 30.01_f64.to_radians() { 0. } else { (turn / 2.).sin() * 1.01 }
}

/// Section `drawn` as a loop in 2D, counter-clockwise.
fn ring_of(drawn: &[[f64; 2]]) -> Vec<P2> {
    let mut ring: Vec<P2> = drawn.iter().map(|q| P2(q[0], q[1])).collect();
    if geom::area(&ring) < 0. {
        ring.reverse();
    }
    ring
}

/// Station `k`'s point of `stations`, or the origin when there is none.
fn point_or(stations: &[(P3, P3)], k: usize) -> P3 {
    stations.get(k).map_or([0.; 3], |s| s.0)
}

/// Loop `ring` (counter-clockwise, three corners or more, enclosing an area) from its seam ([`seam`]), as a [`Path`].
fn path(ring: &[P2]) -> Path {
    let m = ring.len();
    let (e, u) = seam(ring);
    // The corners from the one after the seam (from the seam when it is one), and the points round from the seam.
    let first = if u > 0. { (e + 1) % m } else { e };
    let corners: Vec<P2> = (0..m).map(|k| ring[(first + k) % m]).collect();
    let mut points = Vec::with_capacity(m + 1);
    if u > 0. {
        points.push(ring[e] + (ring[(e + 1) % m] - ring[e]) * u);
    }
    points.extend_from_slice(&corners);
    let p = points.len();
    let mut lengths = Vec::with_capacity(p);
    let mut total = 0.;
    for k in 0..p {
        lengths.push(total);
        total += points[k].dist(points[(k + 1) % p]);
    }
    let shares = lengths.iter().map(|l| if total > 0. { l / total } else { 0. }).collect();
    Path { points, shares, corners }
}

/// `path` resampled to `count` points (at least as many as it has): each of its points the one nearest its share of the way
/// round in `shares` (its own, or those it shares with the other sections), in order, and the points between two of them
/// spread evenly along the side between.
fn resample(path: &Path, shares: &[f64], count: usize) -> Rim {
    let (p, m) = (path.points.len(), path.corners.len());
    // Which point each point of the path is: the nearest its share of the length, after the one before and leaving room for
    // those after.
    let mut index = vec![0; p];
    for k in 1..p {
        let nearest = (shares.get(k).copied().unwrap_or(1.) * count as f64).round() as usize;
        index[k] = nearest.max(index[k - 1] + 1).min(count.saturating_sub(p - k));
    }
    let mut samples = Vec::with_capacity(count);
    for k in 0..p {
        let (from, to) = (index[k], index.get(k + 1).copied().unwrap_or(count));
        let (a, b) = (path.points[k], path.points[(k + 1) % p]);
        for j in from..to {
            samples.push(a + (b - a) * ((j - from) as f64 / (to - from) as f64));
        }
    }
    let offset = p.saturating_sub(m);
    Rim { samples, corners: path.corners.clone(), at: (0..m).filter_map(|v| index.get(v + offset).copied()).collect() }
}

/// A loop's seam, where a blend starts it as it starts the others: where the ray along +x from the middle of its area last
/// leaves it (counter-clockwise, three corners or more), as the side it leaves by and how far along that side, 0 at the side's
/// first corner, which it is taken to be within [`SNAP`]; where the ray misses it (its middle outside it, as a C's is), the
/// first corner counter-clockwise from +x seen from its middle, so a loop that is its own mirror image across the ray (a C
/// opening along it) starts at the same one of its two corners either side, wherever it was drawn from.
fn seam(ring: &[P2]) -> (usize, f64) {
    let m = ring.len();
    let c = geom::centroid(ring);
    let mut found: Option<(f64, usize, f64)> = None;
    for e in 0..m {
        let (a, b) = (ring[e], ring[(e + 1) % m]);
        let d = b - a;
        if d.1 == 0. {
            continue;
        }
        let u = (c.1 - a.1) / d.1;
        let t = a.0 + d.0 * u - c.0;
        if (0. ..=1.).contains(&u) && t > 0. && found.is_none_or(|(far, _, _)| t > far) {
            found = Some((t, e, u));
        }
    }
    match found {
        Some((_, e, u)) => {
            let side = ring[e].dist(ring[(e + 1) % m]);
            if u * side < SNAP {
                (e, 0.)
            } else if (1. - u) * side < SNAP {
                ((e + 1) % m, 0.)
            } else {
                (e, u)
            }
        }
        None => {
            let off = |p: P2| (p.1 - c.1).atan2(p.0 - c.0).rem_euclid(TAU);
            ((0..m).min_by(|i, j| off(ring[*i]).total_cmp(&off(ring[*j]))).unwrap_or(0), 0.)
        }
    }
}

/// The faces capping a blend's ring of `rim`'s points (vertices `base` on), its section standing as `at` reads it: the
/// triangles its corners' loop is cut into, each side along the loop through the ring's points on it, a triangle with points
/// between its corners fanned from its middle (added to `vertices`). Looking on along the rail when `forward`, else back.
/// Whether its corners' loop could be cut into triangles.
fn cap(rim: &Rim, at: &Reading, base: usize, forward: bool, vertices: &mut Vec<P3>, faces: &mut Vec<[usize; 3]>) -> bool {
    let (m, count) = (rim.corners.len(), rim.samples.len());
    let triangles = geom::triangulate(&rim.corners);
    if triangles.len() + 2 != m || rim.at.len() != m || rim.at.iter().any(|j| *j >= count) {
        return false;
    }
    for [a, b, c] in triangles {
        let mut around = Vec::new();
        for (p, q) in [(a, b), (b, c), (c, a)] {
            let (from, to) = (rim.at[p], rim.at[q]);
            if q == (p + 1) % m {
                // A side of the loop: the ring's points along it, from its first corner on to its second.
                around.extend((0..count).map(|step| (from + step) % count).take_while(|j| *j != to).map(|j| base + j));
            } else {
                around.push(base + from);
            }
        }
        let mut fan = if let [x, y, z] = around[..] {
            vec![[x, y, z]]
        } else {
            let middle = vertices.len();
            vertices.push(at.place((rim.corners[a] + rim.corners[b] + rim.corners[c]) * (1. / 3.)));
            (0..around.len()).map(|i| [middle, around[i], around[(i + 1) % around.len()]]).collect()
        };
        if !forward {
            fan.iter_mut().for_each(|t| t.swap(1, 2));
        }
        faces.extend(fan);
    }
    true
}
