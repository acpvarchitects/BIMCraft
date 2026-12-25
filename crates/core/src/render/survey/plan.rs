//! Top survey patches in a floor plan. Their fills and outlines are clipped as model geometry,
//! so the display list also gives the vector exports and picking the visible surface.

use std::{
    collections::{BTreeMap, BTreeSet},
    ops::RangeInclusive,
    sync::{Arc, Mutex},
};

use crate::face::FaceId;
use crate::geom::{self, P2};
use crate::graphics::{Detail, Look};
use crate::model::{Element, Guid, Id, Model, TOL};
use crate::rooms::Rooms;
use crate::shared::Identity;
use crate::survey_area::Seen;
use crate::view_range::PlanRange;
use crate::view3d::P3;
use crate::walls::{Plane, convex_pieces};

use super::super::{Crop, Drawing};

pub(in crate::render) type Bounds = [P2; 2];

pub(in crate::render) struct Surface {
    pub(in crate::render) ring: Vec<P2>,
    pub(in crate::render) plane: Plane,
    pub(in crate::render) bounds: Bounds,
}

impl Surface {
    fn new(ring: Vec<P2>, plane: Plane) -> Option<Self> {
        (ring.len() >= 3 && geom::area(&ring).abs() > 1e-6).then(|| Self { bounds: bounds(&ring), ring, plane })
    }

    pub(in crate::render) fn from_triangle(triangle: [P3; 3], heights: RangeInclusive<f64>, crop: Option<Crop>) -> Option<Self> {
        let plane = Plane::of(&triangle)?;
        let ring = triangle.map(|p| P2(p[0], p[1]));
        let ring = geom::clip(&ring, |p| plane.at(p) - heights.start());
        let ring = geom::clip(&ring, |p| heights.end() - plane.at(p));
        let ring = if let Some(crop) = crop {
            let ring = geom::clip(&ring, |p| crop.framed(p).0 - crop.lo.0);
            let ring = geom::clip(&ring, |p| crop.hi.0 - crop.framed(p).0);
            let ring = geom::clip(&ring, |p| crop.framed(p).1 - crop.lo.1);
            geom::clip(&ring, |p| crop.hi.1 - crop.framed(p).1)
        } else {
            ring
        };
        Self::new(ring, plane)
    }
}

struct Patch<'a> {
    id: Id,
    own_roof: bool,
    surfaces: Vec<Surface>,
    bounds: Bounds,
    outline: &'a [P2],
    holes: &'a [Vec<P2>],
}

#[derive(Default)]
pub(in crate::render) struct Areas {
    visible: Vec<(Id, Seen, bool)>,
}

impl Areas {
    pub(in crate::render) fn is_empty(&self) -> bool {
        self.visible.is_empty()
    }

    pub(in crate::render) fn ids(&self) -> BTreeSet<Id> {
        self.visible.iter().map(|(id, ..)| *id).collect()
    }

    pub(in crate::render) fn paint(&self, d: &mut Drawing, underlay: &mut BTreeSet<Id>) {
        for (id, seen, faded) in &self.visible {
            super::paint_area(d, *id, seen);
            if *faded {
                underlay.insert(*id);
            }
        }
        d.own(None);
    }
}

/// Visible model-space geometry, shared by fitting, the command legend and every framing of a plan.
#[derive(Default)]
pub(crate) struct Cache(Mutex<Option<Entry>>);

struct Entry {
    elements: (u64, u64),
    types: Identity<crate::model::Types>,
    families: Identity<BTreeMap<String, crate::family::Family>>,
    views: BTreeMap<Guid, Arc<Areas>>,
}

impl Entry {
    fn matches(&self, m: &Model) -> bool {
        self.elements == m.elements.state() && self.types.is_of(&m.types) && self.families.is_of(&m.families)
    }
}

impl Cache {
    pub(crate) fn clear(&self) {
        if let Ok(mut entry) = self.0.lock() {
            *entry = None;
        }
    }

    pub(in crate::render) fn get(&self, m: &Model, key: Guid, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Arc<Areas>> {
        if cancelled() {
            return None;
        }
        if let Ok(cache) = self.0.lock()
            && let Some(entry) = cache.as_ref().filter(|e| e.matches(m))
            && let Some(areas) = entry.views.get(&key)
        {
            return Some(Arc::clone(areas));
        }
        let areas = Arc::new(make(m, key, cancelled)?);
        if cancelled() {
            return None;
        }
        if let Ok(mut cache) = self.0.lock() {
            if cache.as_ref().is_none_or(|e| !e.matches(m)) {
                *cache = Some(Entry {
                    elements: m.elements.state(),
                    types: m.types.identity(),
                    families: m.families.identity(),
                    views: BTreeMap::new(),
                });
            }
            if let Some(entry) = cache.as_mut() {
                // A few canvases and sheets can share their work without keeping all the project's views alive.
                if entry.views.len() == 4 && !entry.views.contains_key(&key) {
                    entry.views.pop_first();
                }
                entry.views.insert(key, Arc::clone(&areas));
            }
        }
        Some(areas)
    }
}

pub(in crate::render) fn bounds(ring: &[P2]) -> Bounds {
    ring.iter().fold([P2(f64::INFINITY, f64::INFINITY), P2(f64::NEG_INFINITY, f64::NEG_INFINITY)], |[a, b], p| {
        [P2(a.0.min(p.0), a.1.min(p.1)), P2(b.0.max(p.0), b.1.max(p.1))]
    })
}

pub(in crate::render) fn overlaps([a, b]: Bounds, [c, d]: Bounds) -> bool {
    a.0 <= d.0 && b.0 >= c.0 && a.1 <= d.1 && b.1 >= c.1
}

pub(in crate::render) fn own_roof(e: &Element, level: Guid) -> bool {
    matches!(e, Element::Roof(r) if r.level == level)
}

fn top_candidate(m: &Model, e: &Element, level: Guid, range: &PlanRange) -> bool {
    if let Element::Roof(r) = e
        && r.level != level
    {
        let (eave, ridge) = super::super::roof_heights(m, r);
        return matches!(range.zone(eave, ridge), Some(crate::view_range::Zone::Projection | crate::view_range::Zone::Underlay));
    }
    matches!(
        e,
        Element::Wall(_) | Element::Floor(_) | Element::Roof(_) | Element::Column(_) | Element::StructuralColumn(_) | Element::Footing(_)
    )
}

fn can_cover(m: &Model, e: &Element, level: Guid, range: &PlanRange) -> bool {
    top_candidate(m, e, level, range)
        || e.run().is_some()
        || matches!(e, Element::Component(_) | Element::Stair(_) | Element::Ramp(_) | Element::Railing(_) | Element::Toposolid(_))
}

/// A part participates in projection under the same rules as its host.
fn cover_host<'a>(m: &'a Model, e: &'a Element) -> &'a Element {
    match e {
        Element::Part(p) => m.elements.get(p.host).unwrap_or(e),
        _ => e,
    }
}

/// Projection shared by drawings attached to surfaces in a floor plan or reflected ceiling plan.
pub(in crate::render) struct Projection<'a> {
    pub(in crate::render) level: Guid,
    pub(in crate::render) range: PlanRange,
    pub(in crate::render) crop: Option<Crop>,
    pub(in crate::render) look: &'a Look,
    pub(in crate::render) detail: Detail,
    pub(in crate::render) up: bool,
}

impl Projection<'_> {
    pub(in crate::render) fn heights(&self, roof: bool) -> RangeInclusive<f64> {
        if self.up { self.range.cut..=self.range.top } else { self.range.depth - TOL..=if roof { f64::INFINITY } else { self.range.cut } }
    }

    pub(in crate::render) fn projects(&self, m: &Model, e: &Element) -> bool {
        if self.up {
            // A sloping slab can project only part of its underside into the reflected view's height range.
            let soffit_in_range = |(ring, plane, _): (Vec<P2>, Plane, Plane)| {
                ring.iter().any(|&p| plane.at(p) >= self.range.cut) && ring.iter().any(|&p| plane.at(p) <= self.range.top)
            };
            let bottom = match e {
                Element::Ceiling(c) => m.elevation(c.level) + c.offset,
                Element::Floor(f) => return m.floor_prisms(f).into_iter().any(soffit_in_range),
                Element::Roof(r) => return m.roof_prisms(r).into_iter().any(soffit_in_range),
                Element::Beam(_) => match m.run_geom(e) {
                    Some(beam) => beam.z_span().0,
                    None => return false,
                },
                _ if e.column().is_some() => m.column_span(e).0,
                _ => return false,
            };
            self.range.cut < bottom && bottom <= self.range.top
        } else {
            top_candidate(m, e, self.level, &self.range)
                && !matches!(e, Element::Wall(w) if m.base_z(w) > self.range.cut || m.top_z(w) <= self.range.depth - TOL)
        }
    }

    pub(in crate::render) fn covers(
        &self,
        m: &Model,
        covered: impl Fn(Bounds) -> bool,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Option<Vec<(Surface, bool)>> {
        let index = m.wall_index();
        let mut components = crate::component_geometry::Components::new(m);
        let mut occluders = Vec::new();
        let mut covers = Vec::new();
        for (&id, e) in &m.elements {
            if cancelled() {
                return None;
            }
            let host = cover_host(m, e);
            let candidate = if self.up {
                matches!(host, Element::Ceiling(_) | Element::Floor(_) | Element::Roof(_) | Element::Wall(_))
                    || host.column().is_some()
                    || host.run().is_some()
            } else {
                can_cover(m, host, self.level, &self.range)
            };
            if !candidate || !self.look.shows(id) || cover_box(m, id, e, &index).is_some_and(|b| !covered(b)) {
                continue;
            }
            // A component is projected whole when visible, including the top of a form crossing the cut.
            if let Element::Component(c) = e {
                let (bottom, top) = components.heights(c);
                if bottom < self.range.cut && top > self.range.depth || super::super::over_cut(m, e, &self.range, bottom) {
                    for piece in components.pieces(c).into_iter().filter(|p| super::super::plan_draws(p, self.detail, self.range.cut)) {
                        covers.extend(
                            piece
                                .tris
                                .into_iter()
                                .filter_map(|t| Surface::from_triangle(t, self.heights(true), self.crop))
                                .filter(|s| covered(s.bounds))
                                .map(|s| (s, false)),
                        );
                    }
                }
            } else {
                occluders.push((id, e));
            }
        }
        let projecting;
        let candidates = if self.up {
            projecting = occluders.iter().copied().filter(|(_, e)| self.projects(m, cover_host(m, e))).collect::<Vec<_>>();
            &projecting
        } else {
            &occluders
        };
        crate::view3d::opaque_triangles(m, candidates, &index, self.look, cancelled, |id, t| {
            let host = m.elements.get(id).map(|e| cover_host(m, e));
            let roof = !self.up && host.is_some_and(|e| own_roof(e, self.level));
            let whole = roof || host.is_some_and(|e| matches!(e, Element::Component(_)));
            if let Some(cover) = Surface::from_triangle(t, self.heights(whole), self.crop).filter(|s| covered(s.bounds)) {
                covers.push((cover, roof));
            }
        })?;
        // The projected triangles alone cannot cover the horizontal slice of a solid that crosses the cut plane.
        let part_cuts = super::super::parts::shown(m, occluders.iter().copied(), &self.range, self.up, self.look).cut;
        let cut_outlines = super::super::cut_outlines(m, &occluders, self.range.cut, self.look, Some(&index));
        for (id, ring) in cut_outlines.into_iter().chain(part_cuts) {
            if cancelled() {
                return None;
            }
            let holes = m.elements.get(id).map(|e| m.column_holes(e)).unwrap_or_default();
            let pieces = holes.iter().fold(vec![ring], |pieces, hole| crate::walls::minus(&pieces, hole));
            covers.extend(
                pieces
                    .iter()
                    .filter(|ring| covered(bounds(ring)))
                    .flat_map(|ring| convex_pieces(ring))
                    .filter_map(|ring| Surface::new(ring, Plane::flat(self.range.cut)))
                    .map(|s| (s, false)),
            );
        }
        Some(covers)
    }

    /// The nearer part of a cover hides the face, with the same millimetre tolerance as survey sections.
    pub(in crate::render) fn nearer(&self, face_z: f64, cover_z: f64) -> f64 {
        (if self.up { face_z - cover_z } else { cover_z - face_z }) - 1.0
    }

    pub(in crate::render) fn visible_fill(
        &self,
        surface: Surface,
        own_roof: bool,
        covers: &[(Surface, bool)],
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Option<Vec<Vec<P2>>> {
        let mut pieces = vec![surface.ring];
        for (other, roof) in covers.iter().filter(|(other, _)| overlaps(surface.bounds, other.bounds)) {
            if cancelled() {
                return None;
            }
            let mut hiding = geom::clip(&other.ring, |p| self.nearer(surface.plane.at(p), other.plane.at(p)));
            if *roof && !own_roof {
                hiding = geom::clip(&hiding, |p| self.range.cut - other.plane.at(p));
            }
            if hiding.len() >= 3 && geom::area(&hiding).abs() > 1e-6 {
                let around = bounds(&hiding);
                pieces = pieces
                    .into_iter()
                    .flat_map(|p| if overlaps(bounds(&p), around) { geom::subtract_convex(&p, &hiding) } else { vec![p] })
                    .collect();
                if pieces.is_empty() {
                    break;
                }
            }
        }
        Some(pieces)
    }
}

/// Conservative plan bounds for the common covers. A solid whose bounds are not known still participates.
fn cover_box(m: &Model, id: Id, e: &Element, index: &crate::walls::Index) -> Option<Bounds> {
    match e {
        Element::Wall(w) if !crate::walls::slant::lofted(m, id, Some(index)) && !w.shape.has_points() => {
            let [x0, y0, x1, y1] = crate::walls::reach(m, w)?;
            let ring = crate::walls::outline_in(m, id, Some(index));
            let [a, b] = bounds(&ring);
            Some([P2(x0.min(a.0), y0.min(a.1)), P2(x1.max(b.0), y1.max(b.1))])
        }
        Element::Floor(f) => Some(bounds(&f.boundary)),
        Element::Roof(r) => Some(bounds(&m.roof_outline(r))),
        _ if e.run().is_some_and(|r| r.join) => None,
        _ => match crate::bounds::primitive(m, id) {
            crate::bounds::Bounds::Box([a, b]) => Some([P2(a[0], a[1]), P2(b[0], b[1])]),
            _ => None,
        },
    }
}

/// Normal projection looks down from the cut plane. The plan projects the whole roof on its own level.
fn make(m: &Model, key: Guid, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Areas> {
    let Some(level) = m.plan_level(key).map(|id| m.guid(id)) else { return Some(Areas::default()) };
    let lookup = m.lookup();
    if lookup.rare("surveyarea").next().is_none() {
        return Some(Areas::default());
    }
    let look = Look::of(m, key);
    let range = m.shown_range(key);
    let crop = Crop::of(m, key);
    let projection = Projection { level, range, crop, look: &look, detail: super::super::detail_of(m, key), up: false };
    let rooms = Rooms::new(m);
    let mut patches = Vec::new();
    for id in lookup.rare("surveyarea") {
        if cancelled() {
            return None;
        }
        let Some(Element::SurveyArea(area)) = m.elements.get(id) else { continue };
        if area.face != FaceId::Top || !look.shows(id) {
            continue;
        }
        let Some(e) = m.elements.get(area.host).filter(|e| projection.projects(m, e)) else { continue };
        let Some(chart) = rooms.chart(area.host, area.face) else { continue };
        let roof = own_roof(e, level);
        let surfaces: Vec<_> = crate::survey_area::ifc_patch(area, &chart)
            .into_iter()
            .filter_map(|t| Surface::from_triangle(t, projection.heights(roof), crop))
            .collect();
        let Some(bounds) =
            surfaces.iter().map(|s| s.bounds).reduce(|[a, b], [c, d]| [P2(a.0.min(c.0), a.1.min(c.1)), P2(b.0.max(d.0), b.1.max(d.1))])
        else {
            continue;
        };
        patches.push(Patch { id, own_roof: roof, surfaces, bounds, outline: &area.outline, holes: &area.holes });
    }
    if patches.is_empty() {
        return Some(Areas::default());
    }
    let covers = projection.covers(m, |b| patches.iter().any(|p| overlaps(b, p.bounds)), cancelled)?;
    let mut visible = Vec::new();
    let mut cracks = Vec::new();
    for patch in patches {
        if cancelled() {
            return None;
        }
        let mut fill = Vec::new();
        let mut top = f64::NEG_INFINITY;
        for surface in patch.surfaces {
            let plane = surface.plane;
            let pieces = projection.visible_fill(surface, patch.own_roof, &covers, cancelled)?;
            for ring in pieces {
                top = ring.iter().map(|&p| plane.at(p)).fold(top, f64::max);
                fill.push(ring);
            }
        }
        if fill.is_empty() {
            continue;
        }
        let open =
            matches!(m.elements.get(patch.id),Some(Element::SurveyArea(a)) if matches!(a.kind,crate::survey_area::SurveyKind::Crack(_)));
        let lines = visible_outline(patch.outline, patch.holes, &fill, open);
        let layer = if open { &mut cracks } else { &mut visible };
        layer.push((patch.id, Seen { fill, lines }, !patch.own_roof && range.under(top)));
    }
    // A later survey fill must not cover an earlier crack on the same face.
    visible.extend(cracks);
    Some(Areas { visible })
}

/// Keep only the parts of each original outline edge that border a visible fill piece.
fn visible_outline(outline: &[P2], holes: &[Vec<P2>], fill: &[Vec<P2>], open: bool) -> Vec<(Vec<P2>, bool)> {
    let pieces: Vec<_> = fill
        .iter()
        .map(|ring| {
            let ccw = geom::area(ring) > 0.0;
            let edges: Vec<_> =
                geom::ring_edges(ring).filter(|(a, b)| a.dist(*b) > 1e-9).map(|(a, b)| if ccw { (a, b) } else { (b, a) }).collect();
            (bounds(ring), edges)
        })
        .collect();
    let mut lines = Vec::new();
    for ring in std::iter::once(outline).chain(holes.iter().map(Vec::as_slice)) {
        for (a, b) in geom::ring_edges(ring).take(ring.len().saturating_sub(usize::from(open))) {
            let segment = bounds(&[a, b]);
            let mut spans: Vec<_> = pieces
                .iter()
                .filter(|(bounds, _)| overlaps(*bounds, segment))
                .filter_map(|(_, edges)| crate::survey_area::inside(a, b, edges, 1e-6))
                .collect();
            spans.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut merged: Vec<(f64, f64)> = Vec::new();
            for (p, q) in spans {
                if let Some(last) = merged.last_mut().filter(|last| p <= last.1 + 1e-9) {
                    last.1 = last.1.max(q);
                } else {
                    merged.push((p, q));
                }
            }
            lines.extend(merged.into_iter().map(|(p, q)| (vec![a + (b - a) * p, a + (b - a) * q], false)));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Session;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn fitting_and_framing_share_a_complete_overlay_of_the_view_snapshot() {
        let mut s = Session::new();
        s.script(
            r#"floor {"boundary":[[0,0],[6000,0],[6000,5000],[0,5000]]}
               survey_area {"host":100002,"face":"top","outline":[[500,500],[1500,500],[1500,1500],[500,1500]],"condition":"crust"}"#,
        )
        .unwrap();
        let key = s.model.guid(100000);
        let visits = AtomicUsize::new(0);
        let cancel_during_geometry = || visits.fetch_add(1, Ordering::Relaxed) >= 2;
        assert!(s.model.derived.plan_surveys.get(&s.model, key, &cancel_during_geometry).is_none());
        let fit = s.model.derived.plan_surveys.get(&s.model, key, &|| false).unwrap();
        assert_eq!(fit.ids(), BTreeSet::from([100003]));
        let framed = s.model.derived.plan_surveys.get(&s.model, key, &|| false).unwrap();
        assert!(Arc::ptr_eq(&fit, &framed));
        s.execute("graphics", &json!({"view":100000,"hide_elements":[100002]})).unwrap();
        let hidden = s.model.derived.plan_surveys.get(&s.model, key, &|| false).unwrap();
        assert!(hidden.ids().is_empty());
        assert!(!Arc::ptr_eq(&fit, &hidden));
    }
}
