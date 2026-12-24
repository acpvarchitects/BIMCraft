//! Surface quantities shared by a survey area and the current leaf Parts of its host.

use std::collections::{BTreeMap, btree_map::Entry};

use super::SurveyArea;
use crate::divide::{self, Outcome};
use crate::face::{Chart, FaceId, Surface};
use crate::geom::{self, P2};
use crate::model::{Element, Guid, Id, Model};
use crate::parts::{BuildingPart, MAX_DEPTH};
use crate::view3d::{P3, cross, dot, sub};
use crate::walls::{Plane, shape::FacetIndex};
use bimcraft_i18n::ui_msg;

mod cut;
mod relief;
pub use cut::cut_reason;
pub(crate) use cut::survey_cut;

/// All areas are in mm². The shares are in order of Part ID.
#[derive(Clone, Debug, PartialEq)]
pub struct Breakdown {
    pub net_mm2: f64,
    pub uncovered_mm2: f64,
    pub shares: Vec<Share>,
}

/// A leaf Part's exposed share. The estimated volume is its share times the survey's depth.
#[derive(Clone, Debug, PartialEq)]
pub struct Share {
    pub part: Id,
    pub area_mm2: f64,
    pub volume_mm3: Option<f64>,
}

// The division mesher welds to this order of precision. A deeper face must stay out of the measurement.
const ON_PLANE: f64 = 1e-5;
const ANGLE_EPS: f64 = 1e-8;
const AREA_EPS: f64 = 1e-6;
// The clipping budget is measured in vertex and edge comparisons.
const MAX_CLIP_WORK: usize = 20_000_000;
const MAX_PATCH_PIECES: usize = 4 * crate::csg::MAX_TRIANGLES;

fn too_much_clipping() -> String {
    ui_msg!("Simplify the survey outline or measure smaller areas to reduce the number of intersections.").into()
}

#[cfg(test)]
thread_local! {
    /// The comparisons spent on this thread: the tests assert on it, not on time, which varies with the load of the machine.
    static SPENT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn spend(work: &mut usize, vertices: usize, edges: usize) -> Result<(), String> {
    #[cfg(test)]
    SPENT.with(|n| n.set(n.get().saturating_add(vertices.saturating_mul(edges))));
    *work = work.checked_sub(vertices.saturating_mul(edges)).ok_or_else(too_much_clipping)?;
    Ok(())
}

/// The outward plane and its area scale from the chart's coordinates.
struct FacePlane {
    origin: P3,
    normal: P3,
    stretch: f64,
}

fn curved(face: FaceId) -> String {
    format!("the {} face is curved or changes slope. Choose a flat face", face.name())
}

impl FacePlane {
    fn of(chart: &Chart, anchor: P2) -> Result<Self, String> {
        let nonplanar = || curved(chart.face);
        let face = match &chart.surface {
            Surface::Plane { .. } => Self { origin: chart.point(anchor), normal: chart.normal(anchor), stretch: 1.0 },
            Surface::Side { axis, .. } if axis.arc().is_none() => {
                Self { origin: chart.point(anchor), normal: chart.normal(anchor), stretch: 1.0 }
            }
            Surface::Plan { pieces, up, .. } => {
                let (_, plane) = pieces.first().ok_or("the host face has no surface. Check its geometry")?;
                let stretch = plane.g.length().hypot(1.0);
                let sign = if *up { 1.0 } else { -1.0 };
                let normal = [-plane.g.0, -plane.g.1, 1.0].map(|c| c * sign / stretch);
                let face = Self { origin: [anchor.0, anchor.1, plane.at(anchor)], normal, stretch };
                for (ring, other) in pieces {
                    if (other.g - plane.g).length() > ANGLE_EPS || ring.iter().any(|q| !face.contains([q.0, q.1, other.at(*q)])) {
                        return Err(nonplanar());
                    }
                }
                face
            }
            _ => return Err(nonplanar()),
        };
        if !face.origin.iter().chain(&face.normal).all(|c| c.is_finite())
            || (dot(face.normal, face.normal) - 1.0).abs() > ANGLE_EPS
            || !face.stretch.is_finite()
        {
            return Err("the host face has invalid geometry. Check its plane".into());
        }
        Ok(face)
    }

    fn contains(&self, p: P3) -> bool {
        dot(sub(p, self.origin), self.normal).abs() <= ON_PLANE
    }

    fn has_triangle(&self, tri: [P3; 3]) -> bool {
        let normal = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
        let length = dot(normal, normal).sqrt();
        length > 0.0 && dot(normal, self.normal) >= length * (1.0 - ANGLE_EPS) && tri.into_iter().all(|p| self.contains(p))
    }
}

/// The surveyed face, as the solids of its host's Parts are held against it.
enum Seen {
    /// One plane. `bends`: the host's solid is bent, though this face of it is flat.
    Flat { plane: FacePlane, bends: bool },
    /// The side of a straight wall with a batter or a survey's points: how far a point is out of the nominal side is `out`
    /// times its way `across` from `start`, less `off`.
    Relief { out: f64, off: f64, start: P2, across: P2 },
}

/// Whether there is something of `area` to measure: it is a survey area, no drawn item, and its rings are sound.
fn valid(m: &Model, area: &SurveyArea) -> Result<(), String> {
    if !area.kind.is_area() {
        return Err(ui_msg!("Select a survey area to measure its overlap with Parts.").into());
    }
    super::check(m, "survey area", area)
}

/// The face a valid survey lies on, where the Part meshes can represent its geometry.
fn survey_face(m: &Model, area: &SurveyArea) -> Result<(Chart, Seen), String> {
    valid(m, area)?;
    let mut bends = false;
    if let Some(Element::Wall(w)) = m.elements.get(area.host) {
        let host = m.elements.id(area.host).ok_or("the survey host is missing. Restore it or select another area")?;
        if !w.profile.is_empty() {
            return Err(format!("wall {host} has an edited profile. The survey face does not include its profile cuts"));
        }
        let (end, cap) = (matches!(area.face, FaceId::Start | FaceId::End), matches!(area.face, FaceId::Top | FaceId::Bottom));
        if end && crate::walls::joined_at(m, host, area.face == FaceId::End, None) {
            return Err(format!("the surveyed end of wall {host} is hidden by a join. Choose an exposed face"));
        }
        if crate::walls::slant::lofted(m, host, None) {
            return Err(format!("wall {host} leans or joins a leaning wall. Parts cannot follow that face"));
        }
        let shaped = !w.shape.is_empty();
        if shaped && crate::walls::Axis::of(w).arc().is_some() {
            return Err(curved(area.face));
        }
        bends = m.wall_bends(host);
        if (w.attach_base.is_some() || w.attach_top.is_some()) && shaped && (end || cap) {
            return Err(format!(
                "wall {host} has a shaped face and is attached to another element. Its {} face does not stay flat. Survey one of \
                 its sides, or detach the wall",
                area.face.name()
            ));
        }
    }
    let chart = m
        .face_chart(area.host, area.face)
        .ok_or_else(|| format!("the survey host has no {} face now. Check its host and face", area.face.name()))?;
    let anchor = *area.outline.first().ok_or("the survey area has no outline")?;
    let seen = match &chart.surface {
        Surface::FacetedSide { axis, off, out, .. } => {
            Seen::Relief { out: *out, off: *off, start: axis.start, across: axis.tangent(0.0).perp() }
        }
        _ => Seen::Flat { plane: FacePlane::of(&chart, anchor)?, bends },
    };
    Ok((chart, seen))
}

/// Signed area about the first vertex, to retain precision far from the project origin.
fn signed_area(ring: &[P2]) -> f64 {
    let Some(&origin) = ring.first() else { return 0.0 };
    geom::ring_edges(ring).map(|(a, b)| (a - origin).cross(b - origin)).sum::<f64>() / 2.0
}

/// Convex decomposition in locally translated face coordinates.
fn convex(ring: &[P2], anchor: P2, work: &mut usize) -> Result<Vec<Vec<P2>>, String> {
    let Some(&origin) = ring.first() else { return Ok(Vec::new()) };
    let mut local: Vec<_> = ring.iter().map(|q| *q - origin).collect();
    let area = signed_area(&local);
    if area < 0.0 {
        local.reverse();
    }
    let area = area.abs();
    let n = local.len();
    let convex = (0..n).all(|i| (local[(i + 1) % n] - local[i]).cross(local[(i + 2) % n] - local[(i + 1) % n]) >= -1e-6);
    spend(work, n, 1)?;
    let pieces = if n < 3 {
        Vec::new()
    } else if convex {
        vec![local]
    } else {
        // With k corners left, ear clipping can examine k points for each potential ear.
        // Charge an upper bound on the sum of those comparisons before calling it.
        spend(work, n, n.saturating_mul(n + 2) / 3).map_err(|_| {
            String::from(ui_msg!("The survey or host boundary has too many concave corners to decompose. Simplify the boundary."))
        })?;
        crate::walls::convex_pieces(&local)
    };
    let sum = pieces.iter().map(|piece| signed_area(piece).abs()).sum::<f64>();
    if !area.is_finite() || (area - sum).abs() > AREA_EPS.max(area * 1e-10) {
        return Err("a survey or host boundary cannot be split into convex polygons. Check its outline and openings".into());
    }
    let shift = origin - anchor;
    Ok(pieces.into_iter().map(|piece| piece.into_iter().map(|q| q + shift).collect()).collect())
}

fn bounds(ring: &[P2]) -> (P2, P2) {
    ring.iter().fold((P2(f64::INFINITY, f64::INFINITY), P2(f64::NEG_INFINITY, f64::NEG_INFINITY)), |(lo, hi), q| {
        (P2(lo.0.min(q.0), lo.1.min(q.1)), P2(hi.0.max(q.0), hi.1.max(q.1)))
    })
}

fn bounds_overlap((a, b): (P2, P2), (c, d): (P2, P2)) -> bool {
    a.0 < d.0 && c.0 < b.0 && a.1 < d.1 && c.1 < b.1
}

fn cut_out(
    mut pieces: Vec<Vec<P2>>,
    holes: &[Vec<P2>],
    anchor: P2,
    survey_bounds: (P2, P2),
    work: &mut usize,
) -> Result<Vec<Vec<P2>>, String> {
    for hole in holes {
        if pieces.is_empty() {
            break;
        }
        spend(work, hole.len(), 1)?;
        if !bounds_overlap(survey_bounds, bounds(hole)) {
            continue;
        }
        for cut in convex(hole, anchor, work)? {
            let cut_bounds = bounds(&cut);
            let mut trimmed = Vec::new();
            for piece in pieces {
                spend(work, piece.len(), 1)?;
                if bounds_overlap(cut_bounds, bounds(&piece)) {
                    spend(work, piece.len().saturating_add(cut.len()), cut.len())?;
                    trimmed.extend(geom::subtract_convex(&piece, &cut));
                } else {
                    trimmed.push(piece);
                }
                if trimmed.len() > MAX_PATCH_PIECES {
                    return Err(too_much_clipping());
                }
            }
            pieces = trimmed;
        }
    }
    Ok(pieces)
}

fn clipped(ring: &[P2], boundary: &[P2], work: &mut usize) -> Result<Vec<P2>, String> {
    spend(work, ring.len().saturating_add(boundary.len()), boundary.len())?;
    Ok(super::within(ring, boundary))
}

fn flat_area(pieces: &[Vec<P2>]) -> f64 {
    pieces.iter().fold(0.0, |sum, piece| sum + signed_area(piece).abs())
}

/// The part of the survey a wall join trimmed. A square-ended side is the same set of station
/// strips as in the survey conflict check. Its share already inside the joined face is removed.
fn join_trim(m: &Model, chart: &Chart, anchor: P2, survey: &[Vec<P2>], on_face: &[Vec<P2>], work: &mut usize) -> Result<f64, String> {
    let (Surface::Side { axis, off, z0, .. } | Surface::FacetedSide { axis, off, z0, .. }) = &chart.surface else { return Ok(0.0) };
    let Some(id) = m.elements.id(chart.element) else { return Ok(0.0) };
    let Some(wall) = m.wall(id) else { return Ok(0.0) };
    let index = m.wall_index();
    if ![false, true].into_iter().any(|end| crate::walls::joined_at(m, id, end, Some(&index))) {
        return Ok(0.0);
    }
    let n = if wall.attach_base.is_some() || wall.attach_top.is_some() { 32 } else { 1 };
    let heights = crate::walls::side_heights(m, wall, *off);
    let edge = |i| {
        let u = axis.length() * f64::from(i) / f64::from(n);
        let (lo, hi) = heights(u);
        (P2(u, lo - z0) - anchor, P2(u, hi - z0) - anchor)
    };
    let mut trimmed = 0.0;
    for i in 0..n {
        let (p, s) = edge(i);
        let (q, r) = edge(i + 1);
        let strip = [p, q, r, s];
        let intersect = |pieces: &[Vec<P2>], work: &mut usize| -> Result<f64, String> {
            pieces.iter().try_fold(0.0, |sum, piece| Ok(sum + signed_area(&clipped(piece, &strip, work)?).abs()))
        };
        trimmed += intersect(survey, work)? - intersect(on_face, work)?;
    }
    Ok(trimmed.max(0.0))
}

/// The survey lies on its face, but for what a join trimmed: `on_face` is all of `survey` that does.
fn off_face(m: &Model, chart: &Chart, anchor: P2, survey: &[Vec<P2>], on_face: &[Vec<P2>], work: &mut usize) -> Result<(), String> {
    let own = flat_area(survey);
    let mut outside = own - flat_area(on_face);
    let tolerance = super::OFF_FACE.max(own * super::OFF_SHARE);
    if outside > tolerance {
        outside -= join_trim(m, chart, anchor, survey, on_face, work)?;
        if outside > tolerance {
            return Err(format!(
                "survey area is in conflict: {outside:.0} mm² lies off its host's {} face. Edit its outline to fit the face",
                chart.face.name()
            ));
        }
    }
    Ok(())
}

/// Clip the survey to its gross planar face, then remove the host openings from what remains.
fn patch(m: &Model, area: &SurveyArea, chart: &Chart, anchor: P2) -> Result<Vec<Vec<P2>>, String> {
    let mut work = MAX_CLIP_WORK;
    let on_face = gross_patch(m, area, chart, anchor, &mut work)?;
    cut_out(on_face, &chart.openings, anchor, bounds(&area.outline), &mut work)
}

/// The survey, less its holes, on its gross planar face.
fn gross_patch(m: &Model, area: &SurveyArea, chart: &Chart, anchor: P2, work: &mut usize) -> Result<Vec<Vec<P2>>, String> {
    let survey_bounds = bounds(&area.outline);
    let outline = convex(&area.outline, anchor, work)?;
    let survey = cut_out(outline, &area.holes, anchor, survey_bounds, work)?;
    let mut on_face = Vec::new();
    for ring in &chart.outline {
        spend(work, ring.len(), 1)?;
        if !bounds_overlap(survey_bounds, bounds(ring)) {
            continue;
        }
        for bound in convex(ring, anchor, work)? {
            for piece in &survey {
                let inside = clipped(piece, &bound, work)?;
                if signed_area(&inside).abs() > AREA_EPS {
                    on_face.push(inside);
                    if on_face.len() > MAX_PATCH_PIECES {
                        return Err(too_much_clipping());
                    }
                }
            }
        }
    }
    off_face(m, chart, anchor, &survey, &on_face, work)?;
    Ok(on_face)
}

/// A wall chart's top and bottom run to its location-line ends. The actual wall may stop
/// earlier at a join, and a door can remove some of the bottom. Only keep coplanar caps
/// from the same prisms as the host solid, independent of whether any Part is excluded.
fn on_wall_cap(m: &Model, area: &SurveyArea, face: &FacePlane, anchor: P2, patch: Vec<Vec<P2>>) -> Result<Vec<Vec<P2>>, String> {
    if !matches!(area.face, FaceId::Top | FaceId::Bottom) || !matches!(m.elements.get(area.host), Some(Element::Wall(_))) {
        return Ok(patch);
    }
    let id = m.elements.id(area.host).ok_or("the wall is missing")?;
    let mut work = MAX_CLIP_WORK;
    let mut pieces = Vec::new();
    for prism in crate::walls::prisms(m, id, true) {
        let cap = if area.face == FaceId::Top { prism.top } else { prism.bottom };
        if !prism.ring.iter().all(|q| face.contains([q.0, q.1, cap.at(*q)])) {
            continue;
        }
        for ring in convex(&prism.ring, anchor, &mut work)? {
            for piece in &patch {
                let inside = clipped(piece, &ring, &mut work)?;
                if signed_area(&inside).abs() > AREA_EPS {
                    pieces.push(inside);
                    if pieces.len() > MAX_PATCH_PIECES {
                        return Err(too_much_clipping());
                    }
                }
            }
        }
    }
    Ok(pieces)
}

type PartTree<'a> = BTreeMap<Option<Guid>, Vec<(Id, &'a BuildingPart)>>;

/// Visit the solids of all the leaf Parts of one host. Each divided parent is regenerated once, and the same
/// outcome resolves the meshes for all its children before it is dropped.
struct Leaves<'a> {
    model: &'a Model,
    /// Whether the host's solid is bent.
    bends: bool,
    children: PartTree<'a>,
    show: &'a mut dyn FnMut(Id, &[[P3; 3]]),
}

impl Leaves<'_> {
    fn visit(&mut self, parent: Option<Guid>, divided: Option<&Outcome>, depth: usize, excluded: bool) -> Result<(), String> {
        let Some(children) = self.children.remove(&parent) else { return Ok(()) };
        if depth > MAX_DEPTH {
            return Err(format!("Parts are divided more than {MAX_DEPTH} levels deep. Check the parent relationships"));
        }
        for (id, part) in children {
            let guid = Some(self.model.guid(id));
            if excluded || part.excluded {
                self.visit(guid, None, depth + 1, true)?;
                continue;
            }

            let children = self.children.get(&guid);
            let needs_division =
                children.is_some_and(|children| children.iter().any(|(_, child)| !child.excluded && child.piece.is_some()));
            if children.is_some() && !needs_division {
                self.visit(guid, None, depth + 1, false)?;
                continue;
            }

            let solid = self.solid(id, part, divided)?;
            if needs_division {
                let divided =
                    self.model.part_division(part, &solid).map_err(|why| format!("Part {id}: its division cannot be made: {why}"))?;
                if let Some((stage, why)) = divided.conflicts.first() {
                    return Err(format!("Part {id}: its division is in conflict at {stage}: {why}. Check the division"));
                }
                self.visit(guid, Some(&divided), depth + 1, false)?;
            } else {
                (self.show)(id, &solid);
            }
        }
        Ok(())
    }

    fn solid(&self, id: Id, part: &BuildingPart, divided: Option<&Outcome>) -> Result<Vec<[P3; 3]>, String> {
        let mesh = if let Some(key) = &part.piece {
            let piece = divided.and_then(|outcome| outcome.piece(key)).ok_or_else(|| {
                format!("Part {id}: its parent's division no longer makes piece {key}. Check the division or delete the piece")
            })?;
            let frame = self.model.element_frame(part.host).ok_or("its host has no frame for the Part division")?;
            piece.mesh.iter().map(|tri| tri.map(|q| frame.model(q))).collect()
        } else {
            self.model.part_solid(part).map_err(|why| format!("Part {id}: {why}"))?
        };
        let volume = divide::volume(&mesh);
        // A smoothed layer may have more triangles than the division takes.
        let closed = || divide::is_closed(&mesh) || self.bends && crate::parts::solid::closed(&mesh);
        if mesh.iter().flatten().flatten().any(|c| !c.is_finite()) || !volume.is_finite() || volume <= 0.0 || !closed() {
            return Err(format!("Part {id} has an invalid solid. Check its host and division"));
        }
        Ok(mesh)
    }
}

/// Show the solid of every leaf Part of the area's host, less the excluded ones.
fn leaves(m: &Model, area: &SurveyArea, bends: bool, show: &mut dyn FnMut(Id, &[[P3; 3]])) -> Result<(), String> {
    let mut children = PartTree::new();
    for id in m.parts_of(area.host) {
        if let Some(Element::Part(part)) = m.elements.get(id) {
            children.entry(part.parent).or_default().push((id, part));
        }
    }
    let mut leaves = Leaves { model: m, bends, children, show };
    leaves.visit(None, None, 0, false)?;
    if !leaves.children.is_empty() {
        return Err("the host's Parts have a missing or circular parent relationship. Check the divisions".into());
    }
    Ok(())
}

fn same_surface(one: Id, other: Id) -> String {
    format!("Part {one} and Part {other} cover the same surface. Check the solids and divisions.")
}

fn over_net() -> String {
    ui_msg!("The Parts cover more than the net survey area. Check the solids and divisions.").into()
}

/// Measure the intersection of the current net survey patch with the outward-facing meshes of the
/// host's eligible leaf Parts. Coplanarity excludes layers set back from the surveyed face.
pub fn measure(m: &Model, area: &SurveyArea) -> Result<Breakdown, String> {
    Host::new(m).measure(area)
}

/// Measures the surveys of one host. A surveyed face takes long to lay out, and so do the solids of its Parts, so one that
/// bends keeps them from one survey to the next.
pub(crate) struct Host<'m> {
    model: &'m Model,
    faces: BTreeMap<FaceId, relief::Face>,
    /// The solids of its leaf Parts, or why they can't be had.
    solids: Option<Result<relief::Solids, String>>,
}

impl<'m> Host<'m> {
    pub(crate) fn new(model: &'m Model) -> Self {
        Self { model, faces: BTreeMap::new(), solids: None }
    }

    /// [`measure`] of a survey on this host, the same for every call.
    pub(crate) fn measure(&mut self, area: &SurveyArea) -> Result<Breakdown, String> {
        let m = self.model;
        let face = match self.faces.entry(area.face) {
            Entry::Occupied(known) => {
                valid(m, area)?;
                known.into_mut()
            }
            Entry::Vacant(place) => {
                let (chart, seen) = survey_face(m, area)?;
                if let Seen::Flat { plane, bends: false } = &seen {
                    return flat(m, area, &chart, plane);
                }
                place.insert(relief::Face::new(chart, seen))
            }
        };
        relief::measure(m, area, face, &mut self.solids)
    }
}

/// [`measure`] on a flat face of a host that does not bend.
fn flat(m: &Model, area: &SurveyArea, chart: &Chart, face: &FacePlane) -> Result<Breakdown, String> {
    let anchor = *area.outline.first().ok_or("the survey area has no outline")?;
    let stretch = face.stretch;
    let patch = patch(m, area, chart, anchor)?;
    let patch = on_wall_cap(m, area, face, anchor, patch)?;
    let net_mm2 = flat_area(&patch) * stretch;
    let (mut owners, mut facets) = (Vec::new(), Vec::new());
    leaves(m, area, false, &mut |id, solid| {
        for tri in solid.iter().filter(|tri| face.has_triangle(**tri)) {
            facets.push((tri.map(|p| chart.uv(p) - anchor), Plane::flat(0.0)));
            owners.push(id);
        }
    })?;

    if facets.is_empty() || patch.is_empty() {
        return Ok(Breakdown { net_mm2, uncovered_mm2: net_mm2, shares: Vec::new() });
    }

    let index = FacetIndex::new(&facets);
    let mut work = MAX_CLIP_WORK;
    let mut quantities = BTreeMap::<Id, f64>::new();
    for region in &patch {
        for i in index.overlapping_ring(region) {
            spend(&mut work, region.len(), 3)?;
            let (tri, _) = facets[i];
            let clipped = super::within(region, &tri);
            let overlap = signed_area(&clipped).abs() * stretch;
            if overlap <= AREA_EPS {
                continue;
            }
            let owner = owners[i];
            for j in index.overlapping_ring(&clipped).into_iter().filter(|j| *j > i) {
                spend(&mut work, clipped.len(), 3)?;
                let duplicate = super::within(&clipped, &facets[j].0);
                if signed_area(&duplicate).abs() * stretch > AREA_EPS {
                    return Err(same_surface(owner, owners[j]));
                }
            }
            *quantities.entry(owner).or_default() += overlap;
        }
    }
    let shares: Vec<_> = quantities
        .into_iter()
        .map(|(part, area_mm2)| Share { part, area_mm2, volume_mm3: area.depth.map(|depth| depth * area_mm2) })
        .collect();
    let covered = shares.iter().map(|share| share.area_mm2).sum::<f64>();
    if covered - net_mm2 > AREA_EPS.max(net_mm2 * 1e-10) {
        return Err(over_net());
    }
    let missing = net_mm2 - covered;
    let uncovered_mm2 = if missing <= AREA_EPS.max(net_mm2 * 1e-10) { 0.0 } else { missing };
    Ok(Breakdown { net_mm2, uncovered_mm2, shares })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(tooth: f64, shift: P2) -> Vec<P2> {
        (0..544)
            .map(|i| {
                let angle = std::f64::consts::TAU * f64::from(i) / 544.0;
                let radius = if i % 2 == 0 { 9000.0 } else { tooth };
                P2(angle.cos() * radius, angle.sin() * radius) + shift
            })
            .collect()
    }

    #[test]
    fn large_convex_rings_avoid_the_concave_decomposition_limit() {
        let mut work = MAX_CLIP_WORK;
        assert_eq!(convex(&ring(9000.0, P2::default()), P2::default(), &mut work).unwrap().len(), 1);
        assert!(convex(&ring(7000.0, P2::default()), P2::default(), &mut work).unwrap_err().contains("too many concave corners"));
    }

    #[test]
    fn disjoint_openings_are_skipped_before_decomposition() {
        let piece = vec![P2(0.0, 0.0), P2(100.0, 0.0), P2(100.0, 100.0), P2(0.0, 100.0)];
        let bounds = bounds(&piece);
        let remote = ring(7000.0, P2(20_000.0, 0.0));
        let mut work = MAX_CLIP_WORK;
        let clipped = cut_out(vec![piece.clone()], &[remote], P2::default(), bounds, &mut work).unwrap();
        assert_eq!(clipped, vec![piece]);
    }
}
