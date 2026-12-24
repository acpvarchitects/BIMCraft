//! Surveys on a wall that bends: a battered or surveyed face, the plumb faces beside it, and the faces of a wall that ends on
//! one. The patch is laid on the face's facets, and what of the solids lies on the same facets covers it.

use std::collections::{BTreeMap, HashMap};

use super::*;
use crate::divide::THIN;
use crate::parts::Source;

/// How far off the face a solid may be and still be on it, mm, square to the face: what bending, dividing and welding a
/// solid can move a corner by, and well under the thinnest layer.
pub(super) const ON_BENT: f64 = 1e-3;

/// A piece of the patch on one plane of the face: its ring in `(u, v)` less the anchor, the plane's outward displacement in
/// the face's own `(u, v)`, and how much longer the face is there than `(u, v)`.
pub(super) struct Cell {
    pub ring: Vec<P2>,
    pub plane: Plane,
    pub stretch: f64,
    /// 1, or -1 for a fold of the host's solid, which takes back what another piece has too many ([`Facing::turn`]).
    turn: f64,
}

impl Cell {
    fn area(&self) -> f64 {
        signed_area(&self.ring).abs() * self.stretch * self.turn
    }

    /// `ring`, a part of this piece, on its plane.
    fn part(&self, ring: Vec<P2>, turn: f64) -> Cell {
        Cell { ring, plane: self.plane, stretch: self.stretch, turn: self.turn * turn }
    }
}

/// A survey on its face: what is left of it, and what the outlines of the openings through its host take.
pub(super) struct Patch {
    pub cells: Vec<Cell>,
    taken: Vec<Cell>,
}

/// A triangle of a solid on the face: its corners in `(u, v)`, and how far out each is.
struct Facing<K> {
    uv: [P2; 3],
    off: [f64; 3],
    /// 1 where it looks the way the face does. -1 where it looks back, on a flat face: a bent layer's end or top may be
    /// triangled with a fold, two triangles out and one in over the same place, which is there once.
    turn: f64,
    owner: K,
}

/// The triangles of some solids on a face, found by where they are.
struct Shown<K> {
    tris: Vec<Facing<K>>,
    index: FacetIndex,
}

impl<K> Shown<K> {
    fn new(tris: Vec<Facing<K>>) -> Self {
        let index = FacetIndex::new(&tris.iter().map(|t| (t.uv, Plane::flat(0.0))).collect::<Vec<_>>());
        Self { tris, index }
    }
}

/// The solids of a host's leaf Parts.
pub(super) type Solids = Vec<(Id, Vec<[P3; 3]>)>;

/// A face of a host that bends, with what each survey on it is held against, made when the first one asks.
pub(super) struct Face {
    chart: Chart,
    seen: Seen,
    host: Option<Against>,
    parts: Option<Shown<Id>>,
}

/// The host's own solid on a face.
struct Against {
    solid: Shown<usize>,
    /// What looks the way a sloping top or bottom does off its plane, of a wall that ends on a shaped one: its end moves level
    /// and takes the slope with it.
    adrift: Option<Shown<usize>>,
}

impl Face {
    pub(super) fn new(chart: Chart, seen: Seen) -> Self {
        Self { chart, seen, host: None, parts: None }
    }
}

/// What of a patch a set of triangles covers, mm² on the face.
struct Cover<K> {
    shares: BTreeMap<K, f64>,
    /// The patch's pieces under the triangles.
    cells: Vec<Cell>,
    /// What is covered more than once, and two owners that cover the same of it.
    twice: f64,
    first: Option<(K, K)>,
}

impl<K> Cover<K> {
    fn total(&self) -> f64 {
        self.shares.values().sum()
    }
}

/// What two convex rings share, as [`clipped`] has it. Most that come up are neighbours, and lie either side of one of their
/// edges: that is found first, and spends as many comparisons as it takes.
fn shared(ring: &[P2], other: &[P2], work: &mut usize) -> Result<Vec<P2>, String> {
    // Thinner than this between two rings is nothing, mm.
    const APART: f64 = 1e-8;
    // Looking along the sides of a round outline costs more than clipping it.
    const SIDES: usize = 32;
    if ring.len().max(other.len()) > SIDES {
        return clipped(ring, other, work);
    }
    for (ring, other) in [(ring, other), (other, ring)] {
        let turn = if signed_area(ring) < 0.0 { -1.0 } else { 1.0 };
        // Two corners that clipping left all but on one another say nothing of the way.
        for (a, b) in geom::ring_edges(ring).filter(|(a, b)| a.dist(*b) > 1e-3) {
            spend(work, other.len(), 1)?;
            let way = (b - a) * turn;
            let near = way.length() * APART;
            // Clipping may leave an edge that runs back on another, too: the ring itself has to lie on its side of it.
            if other.iter().all(|q| way.cross(*q - a) <= near) && ring.iter().all(|q| way.cross(*q - a) >= -near) {
                return Ok(Vec::new());
            }
        }
    }
    clipped(ring, other, work)
}

/// `pieces` cut where the face goes from one facet to another.
fn on_facets(chart: &Chart, anchor: P2, pieces: &[Vec<P2>], work: &mut usize) -> Result<Vec<Cell>, String> {
    let (Surface::FacetedSide { facets, .. }, Some(index)) = (&chart.surface, &chart.facet_index) else { return Ok(Vec::new()) };
    let mut cells = Vec::new();
    for piece in pieces {
        let around = bounds(piece);
        let placed: Vec<P2> = piece.iter().map(|q| *q + anchor).collect();
        for i in index.overlapping_convex(&placed) {
            let Some((facet, plane)) = facets.get(i) else { continue };
            let facet = facet.map(|q| q - anchor);
            if !bounds_overlap(around, bounds(&facet)) {
                continue;
            }
            let ring = shared(piece, &facet, work)?;
            if signed_area(&ring).abs() > AREA_EPS {
                cells.push(Cell { ring, plane: *plane, stretch: plane.g.length().hypot(1.0), turn: 1.0 });
                if cells.len() > MAX_PATCH_PIECES {
                    return Err(too_much_clipping());
                }
            }
        }
    }
    Ok(cells)
}

/// The survey on its face, less its holes and the openings through its host, each piece on one plane.
pub(super) fn patch_of(m: &Model, area: &SurveyArea, chart: &Chart, seen: &Seen, anchor: P2) -> Result<Patch, String> {
    let mut work = MAX_CLIP_WORK;
    let on = if let Seen::Flat { plane, .. } = seen {
        let flat = |ring| Cell { ring, plane: Plane::flat(0.0), stretch: plane.stretch, turn: 1.0 };
        gross_patch(m, area, chart, anchor, &mut work)?.into_iter().map(flat).collect()
    } else {
        let outline = convex(&area.outline, anchor, &mut work)?;
        let survey = cut_out(outline, &area.holes, anchor, bounds(&area.outline), &mut work)?;
        // The facets tile the face, so what none of them holds lies off it.
        let on = on_facets(chart, anchor, &survey, &mut work)?;
        let on_face: Vec<_> = on.iter().map(|cell| cell.ring.clone()).collect();
        off_face(m, chart, anchor, &survey, &on_face, &mut work)?;
        on
    };
    less_openings(on, area, chart, anchor, &mut work)
}

/// `on`, the survey on its face, parted by the outlines of the openings through its host.
fn less_openings(on: Vec<Cell>, area: &SurveyArea, chart: &Chart, anchor: P2, work: &mut usize) -> Result<Patch, String> {
    let survey_bounds = bounds(&area.outline);
    let mut cuts = Vec::new();
    for opening in &chart.openings {
        spend(work, opening.len(), 1)?;
        if bounds_overlap(survey_bounds, bounds(opening)) {
            cuts.extend(convex(opening, anchor, work)?);
        }
    }
    if cuts.is_empty() {
        return Ok(Patch { cells: on, taken: Vec::new() });
    }
    let index = FacetIndex::of_rings(&cuts);
    let mut patch = Patch { cells: Vec::new(), taken: Vec::new() };
    for cell in on {
        let mut left = vec![cell.ring.clone()];
        for cut in index.overlapping_convex(&cell.ring).into_iter().filter_map(|i| cuts.get(i)) {
            let around = bounds(cut);
            let mut trimmed = Vec::new();
            for piece in left {
                let inside = if bounds_overlap(around, bounds(&piece)) { clipped(&piece, cut, work)? } else { Vec::new() };
                if signed_area(&inside).abs() <= AREA_EPS {
                    trimmed.push(piece);
                    continue;
                }
                spend(work, piece.len().saturating_add(cut.len()), cut.len())?;
                trimmed.extend(geom::subtract_convex(&piece, cut));
                patch.taken.push(cell.part(inside, 1.0));
            }
            left = trimmed;
        }
        patch.cells.extend(left.into_iter().filter(|ring| signed_area(ring).abs() > AREA_EPS).map(|ring| cell.part(ring, 1.0)));
        if patch.cells.len() + patch.taken.len() > MAX_PATCH_PIECES {
            return Err(too_much_clipping());
        }
    }
    Ok(patch)
}

/// Triangle `tri` of a solid as the face sees it, if it is there to see: on a flat face only one that lies on it.
fn facing<K>(seen: &Seen, chart: &Chart, owner: K, tri: &[P3; 3]) -> Option<Facing<K>> {
    let normal = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
    let uv = tri.map(|p| chart.uv(p));
    match seen {
        Seen::Flat { plane, .. } => {
            let out = dot(normal, plane.normal);
            let along = out.abs() > 0.5 * dot(normal, normal).sqrt();
            let on = tri.iter().all(|p| dot(sub(*p, plane.origin), plane.normal).abs() <= ON_BENT);
            (along && on).then(|| Facing { uv, off: [0.0; 3], turn: out.signum(), owner })
        }
        Seen::Relief { out, off, start, across } => {
            let square = *across * *out;
            // A jamb, an end or a level cap looks along the face and covers none of it.
            (P2(normal[0], normal[1]).dot(square) > 0.0 && signed_area(&uv).abs() > AREA_EPS).then(|| Facing {
                uv,
                off: tri.map(|p| out * ((P2(p[0], p[1]) - *start).dot(*across) - off)),
                turn: 1.0,
                owner,
            })
        }
    }
}

/// Whether the triangle whose corners are `uv` and stand `off` out lies on the cell's plane all over `region`, which both hold.
/// Both are flat there, so its corners tell.
fn lies_on(cell: &Cell, anchor: P2, uv: &[P2; 3], off: &[f64; 3], region: &[P2]) -> bool {
    let [a, b, c] = *uv;
    let twice = (b - a).cross(c - a);
    // On a face that is near level, the layer behind is close by square to it, but never along the wall's normal.
    let near = (ON_BENT * cell.stretch).min(THIN / 2.0);
    region.iter().all(|&q| {
        let (v, w) = ((q - a).cross(c - a) / twice, (b - a).cross(q - a) / twice);
        let weights = [1.0 - v - w, v, w].map(|x| x.clamp(0.0, 1.0));
        let off = weights.iter().zip(off).map(|(k, d)| k * d).sum::<f64>() / weights.iter().sum::<f64>();
        (off - cell.plane.at(q + anchor)).abs() <= near
    })
}

/// What of `cells` the triangles that lie on them cover, by owner.
fn covering<K: Copy + Ord>(cells: &[Cell], anchor: P2, shown: &Shown<K>) -> Result<Cover<K>, String> {
    let mut work = MAX_CLIP_WORK;
    let mut cover = Cover { shares: BTreeMap::new(), cells: Vec::new(), twice: 0.0, first: None };
    let near = |ring: &[P2]| shown.index.overlapping_convex(&ring.iter().map(|q| *q + anchor).collect::<Vec<_>>());
    for cell in cells {
        let around = bounds(&cell.ring);
        let mut held = Vec::new();
        for i in near(&cell.ring) {
            let Some(tri) = shown.tris.get(i) else { continue };
            let uv = tri.uv.map(|q| q - anchor);
            if !bounds_overlap(around, bounds(&uv)) {
                continue;
            }
            let region = shared(&cell.ring, &uv, &mut work)?;
            if signed_area(&region).abs() > AREA_EPS && lies_on(cell, anchor, &uv, &tri.off, &region) {
                held.push((i, tri.owner, tri.turn, region));
            }
        }
        // The cells don't overlap, so only what one of them holds can be covered twice. Where triangles cover a place n times,
        // out less in, the pairs of them there and those that look in add up to n (n - 1) / 2: none for a fold, whose n is 1.
        let mut twice = 0.0;
        let at: HashMap<usize, usize> = held.iter().enumerate().map(|(k, (i, ..))| (*i, k)).collect();
        for (i, owner, turn, region) in &held {
            if *turn < 0.0 {
                twice += signed_area(region).abs();
            }
            if held.len() < 2 {
                break;
            }
            let around = bounds(region);
            for j in near(region).into_iter().filter(|j| j > i) {
                let Some((_, other, back, also)) = at.get(&j).and_then(|k| held.get(*k)) else { continue };
                if !bounds_overlap(around, bounds(also)) {
                    continue;
                }
                let both = signed_area(&shared(region, also, &mut work)?).abs();
                if both > AREA_EPS {
                    twice += both * turn * back;
                    if turn * back > 0.0 && owner != other {
                        cover.first.get_or_insert((*owner, *other));
                    }
                }
            }
        }
        cover.twice += twice * cell.stretch * cell.turn;
        for (_, owner, turn, ring) in held {
            let piece = cell.part(ring, turn);
            *cover.shares.entry(owner).or_default() += piece.area();
            cover.cells.push(piece);
        }
    }
    Ok(cover)
}

/// How much of the patch may go astray where solids and facets meet, mm²: a division's precision either side of every edge.
pub(super) fn slack(chart: &Chart, area: &SurveyArea, net: f64) -> f64 {
    let around = chart.length(&area.outline) + area.holes.iter().map(|hole| chart.length(hole)).sum::<f64>();
    slack_of(around, net)
}

/// [`slack`] of a patch `around` mm round and `net` mm² large.
pub(super) fn slack_of(around: f64, net: f64) -> f64 {
    (1e-4 * around).min(net * 1e-4).max(AREA_EPS)
}

/// The host's own solid on a face, whatever Parts are excluded or divided.
fn against(m: &Model, area: &SurveyArea, chart: &Chart, seen: &Seen) -> Result<Against, String> {
    let id = m.elements.id(area.host).ok_or("the wall is missing")?;
    let apart = m.wall_apart(id);
    let layered = m
        .parts_of(id)
        .into_iter()
        .any(|part| matches!(m.elements.get(part), Some(Element::Part(p)) if p.parent.is_none() && matches!(p.source, Source::Layer(_))));
    // Its layers are bent each by itself, and near a corner may differ from the wall.
    let solids = if layered { apart.layers.as_ref().map_err(Clone::clone)?.iter().collect() } else { vec![&apart.whole] };
    let tris = || solids.iter().enumerate().flat_map(|(k, solid)| solid.iter().map(move |tri| (k, tri)));
    let solid = Shown::new(tris().filter_map(|(k, tri)| facing(seen, chart, k, tri)).collect());
    let attached = m.wall(id).is_some_and(|w| w.attach_base.is_some() || w.attach_top.is_some());
    let adrift = match seen {
        Seen::Flat { plane, .. }
            if attached && plane.normal[2].abs() < 1.0 - 1e-12 && matches!(area.face, FaceId::Top | FaceId::Bottom) =>
        {
            Some(Shown::new(
                tris()
                    .filter(|(_, tri)| {
                        let normal = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
                        dot(normal, plane.normal) > 0.5 * dot(normal, normal).sqrt()
                            && tri.iter().any(|p| dot(sub(*p, plane.origin), plane.normal).abs() > ON_BENT)
                    })
                    .map(|(owner, tri)| Facing { uv: tri.map(|p| chart.uv(p)), off: [0.0; 3], turn: 1.0, owner })
                    .collect(),
            ))
        }
        _ => None,
    };
    Ok(Against { solid, adrift })
}

/// The patch held against the host's own solid. Where a join, an attachment or an opening takes the solid off the charted
/// face there is an error: a Part would leave the patch uncovered with nothing missing. A top's or a bottom's chart runs to
/// the ends of the location line, so there the solid says what of it is real; and the outline of an opening may be larger
/// than its void (the hull of an arch, the wide end of a splay), so there it says what of the face is left.
fn guard(m: &Model, area: &SurveyArea, chart: &Chart, anchor: P2, patch: Patch, host: &Against) -> Result<Vec<Cell>, String> {
    let Patch { mut cells, taken } = patch;
    let cover = covering(&cells, anchor, &host.solid)?;
    let astray = || {
        let id = m.elements.id(area.host).unwrap_or_default();
        format!(
            "the {} face of wall {id} does not follow its solid under this survey, by a join, an attachment or an opening. Keep the \
             outline clear of it and of the facets of the face that reach it",
            area.face.name()
        )
    };
    let net = cells.iter().map(Cell::area).sum::<f64>();
    let within = slack(chart, area, net);
    if matches!(area.face, FaceId::Top | FaceId::Bottom) {
        if cover.twice > within {
            return Err(astray());
        }
        if let Some(adrift) = &host.adrift {
            // Over a sill or under a lintel there is wall as well, but where nothing of it lies on the plane it left it.
            let loose = covering(&cells, anchor, adrift)?;
            if loose.total() - covering(&loose.cells, anchor, &host.solid)?.total() > within {
                return Err(astray());
            }
        }
        return Ok(cover.cells);
    }
    // Two layers over one another are the Parts' own fault, and said of them.
    if (net - (cover.total() - cover.twice)).abs() > within {
        return Err(astray());
    }
    if !taken.is_empty() {
        let left = covering(&taken, anchor, &host.solid)?;
        // The solid and the outline of an opening meet as nearly as they do along the survey's own.
        let around = chart.openings.iter().map(|ring| chart.length(ring)).sum::<f64>();
        if left.total() > within + 1e-4 * around {
            if left.twice > within {
                return Err(astray());
            }
            cells.extend(left.cells);
        }
    }
    Ok(cells)
}

/// [`super::measure`] on a wall that bends. `solids` are its Parts', shared by its faces.
pub(super) fn measure(
    m: &Model,
    area: &SurveyArea,
    face: &mut Face,
    solids: &mut Option<Result<Solids, String>>,
) -> Result<Breakdown, String> {
    let anchor = *area.outline.first().ok_or("the survey area has no outline")?;
    let Face { chart, seen, host, parts } = face;
    let patch = patch_of(m, area, chart, seen, anchor)?;
    let host = match host {
        Some(host) => host,
        None => host.insert(against(m, area, chart, seen)?),
    };
    let cells = guard(m, area, chart, anchor, patch, host)?;
    let net_mm2 = cells.iter().map(Cell::area).sum::<f64>();
    let slack = slack(chart, area, net_mm2);
    let parts = match parts {
        Some(parts) => parts,
        None => {
            let made = solids.get_or_insert_with(|| {
                let mut solids = Solids::new();
                leaves(m, area, true, &mut |id, solid| solids.push((id, solid.to_vec())))?;
                Ok(solids)
            });
            let tris = made.as_ref().map_err(Clone::clone)?.iter().flat_map(|(id, solid)| solid.iter().map(move |tri| (*id, tri)));
            parts.insert(Shown::new(tris.filter_map(|(id, tri)| facing(seen, chart, id, tri)).collect()))
        }
    };
    let cover = covering(&cells, anchor, parts)?;
    if cover.twice > slack {
        return Err(cover.first.map_or_else(over_net, |(one, other)| same_surface(one, other)));
    }
    let total = cover.total();
    if total - net_mm2 > slack {
        return Err(over_net());
    }
    // A sliver along a seam is no share.
    let shares: Vec<_> = cover.shares.into_iter().filter(|(_, share)| *share > slack).collect();
    let covered = shares.iter().map(|(_, share)| share).sum::<f64>();
    // Within the slack the shares are all of the net area, and add up to it.
    let whole = covered > 0.0 && net_mm2 - total <= slack;
    let scale = if whole { net_mm2 / covered } else { 1.0 };
    let shares: Vec<_> = shares
        .into_iter()
        .map(|(part, share)| (part, share * scale))
        .map(|(part, area_mm2)| Share { part, area_mm2, volume_mm3: area.depth.map(|depth| depth * area_mm2) })
        .collect();
    Ok(Breakdown { net_mm2, uncovered_mm2: if whole { 0.0 } else { (net_mm2 - covered).max(0.0) }, shares })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Session;
    use serde_json::{Value, json};

    /// The facets of a face smoothed through its most points are reached through an index: a small survey costs little, the
    /// whole side a small share of what a measure may spend.
    #[test]
    fn a_dense_face_is_measured_within_its_budget() {
        let mut s = Session::new();
        let mut run = |command: &str, params: Value| s.execute(command, &params).unwrap();
        let wall = run("wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000}))["ids"][0].clone();
        run("create_parts", json!({"id": wall}));
        let points: Value = (0..50)
            .flat_map(|i| (0..40).map(move |j| json!({"at": [60 + i * 118, 37 + j * 74], "z": f64::from((i * 7 + j * 13) % 11) - 5.0})))
            .collect();
        run("edit_wall_face_shape", json!({"id": wall, "face": "exterior", "points": points, "smooth": true}));
        let mut survey = |outline: Value| {
            run("survey_area", json!({"host": wall, "face": "exterior", "outline": outline, "condition": "crust"}))["id"].as_u64().unwrap()
        };
        let small = survey(json!([[2900, 1400], [3100, 1400], [3100, 1600], [2900, 1600]]));
        let whole = survey(json!([[0, 0], [6000, 0], [6000, 3000], [0, 3000]]));
        for (id, most) in [(small, MAX_CLIP_WORK / 100), (whole, MAX_CLIP_WORK)] {
            let Some(Element::SurveyArea(area)) = s.model.elements.get(id) else { panic!("no survey area {id}") };
            SPENT.with(|n| n.set(0));
            let made = super::super::measure(&s.model, area).unwrap();
            let spent = SPENT.with(std::cell::Cell::get);
            assert_eq!(made.uncovered_mm2, 0.0, "{made:?}");
            // The patch, the host's solid and the Parts, together: each may spend as much, and the whole side takes 6.9 million.
            assert!(spent < most, "{spent} comparisons");
        }
    }
}
