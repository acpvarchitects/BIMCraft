//! Top survey patches in a floor plan. Their fills and outlines are clipped as model geometry,
//! so the display list also gives the vector exports and picking the visible surface.

use std::{collections::BTreeSet, ops::RangeInclusive};

use crate::face::FaceId;
use crate::geom::{self, P2};
use crate::graphics::Look;
use crate::model::{Element, Guid, Id, Model, TOL};
use crate::rooms::Rooms;
use crate::survey_area::Seen;
use crate::view_range::PlanRange;
use crate::view3d::{P3, Scene};
use crate::walls::{Plane, convex_pieces};

use super::super::Drawing;

type Bounds = [P2; 2];

struct Surface {
    ring: Vec<P2>,
    plane: Plane,
    bounds: Bounds,
}

impl Surface {
    fn new(ring: Vec<P2>, plane: Plane) -> Option<Self> {
        (ring.len() >= 3 && geom::area(&ring).abs() > 1e-6).then(|| Self { bounds: bounds(&ring), ring, plane })
    }

    fn from_triangle(triangle: [P3; 3], heights: RangeInclusive<f64>, crop: Option<Bounds>) -> Option<Self> {
        let plane = Plane::of(&triangle)?;
        let ring = triangle.map(|p| P2(p[0], p[1]));
        let ring = geom::clip(&ring, |p| plane.at(p) - heights.start());
        let ring = geom::clip(&ring, |p| heights.end() - plane.at(p));
        let ring = if let Some([a, b]) = crop {
            let ring = geom::clip(&ring, |p| p.0 - a.0);
            let ring = geom::clip(&ring, |p| b.0 - p.0);
            let ring = geom::clip(&ring, |p| p.1 - a.1);
            geom::clip(&ring, |p| b.1 - p.1)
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

pub(in crate::render) struct Areas {
    visible: Vec<(Id, Seen, bool)>,
}

impl Areas {
    pub(in crate::render) fn ids(&self) -> BTreeSet<Id> {
        self.visible.iter().map(|(id, ..)| *id).collect()
    }

    pub(in crate::render) fn paint(self, d: &mut Drawing, underlay: &mut BTreeSet<Id>) {
        for (id, seen, faded) in self.visible {
            super::paint_area(d, id, &seen);
            if faded {
                underlay.insert(id);
            }
        }
        d.own(None);
    }
}

fn bounds(ring: &[P2]) -> Bounds {
    ring.iter().fold([P2(f64::INFINITY, f64::INFINITY), P2(f64::NEG_INFINITY, f64::NEG_INFINITY)], |[a, b], p| {
        [P2(a.0.min(p.0), a.1.min(p.1)), P2(b.0.max(p.0), b.1.max(p.1))]
    })
}

fn overlaps([a, b]: Bounds, [c, d]: Bounds) -> bool {
    a.0 <= d.0 && b.0 >= c.0 && a.1 <= d.1 && b.1 >= c.1
}

fn own_roof(e: &Element, level: Guid) -> bool {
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

/// Normal projection looks down from the cut plane. The plan projects the whole roof on its own level.
pub(in crate::render) fn areas(
    m: &Model,
    rooms: &Rooms<'_>,
    elements: &[(Id, &Element)],
    look: &Look,
    level: Guid,
    (range, crop): (&PlanRange, Option<Bounds>),
    cuts: &[(Id, Vec<P2>)],
) -> Areas {
    let patches: Vec<_> = elements
        .iter()
        .filter_map(|&(id, e)| {
            let Element::SurveyArea(area) = e else { return None };
            if area.face != FaceId::Top || !look.shows(id) {
                return None;
            }
            let host = m.elements.id(area.host)?;
            let e = m.elements.get(host).filter(|e| look.shows(host) && top_candidate(m, e, level, range))?;
            let chart = rooms.chart(area.host, area.face)?;
            let roof = own_roof(e, level);
            let high = if roof { f64::INFINITY } else { range.cut };
            let surfaces: Vec<_> = crate::survey_area::ifc_patch(area, &chart)
                .into_iter()
                .filter_map(|t| Surface::from_triangle(t, range.depth - TOL..=high, crop))
                .collect();
            let bounds = surfaces
                .iter()
                .map(|s| s.bounds)
                .reduce(|[a, b], [c, d]| [P2(a.0.min(c.0), a.1.min(c.1)), P2(b.0.max(d.0), b.1.max(d.1))])?;
            Some(Patch { id, own_roof: roof, surfaces, bounds, outline: &area.outline, holes: &area.holes })
        })
        .collect();
    if patches.is_empty() {
        return Areas { visible: Vec::new() };
    }
    let covered = |bounds| patches.iter().any(|p| overlaps(bounds, p.bounds));
    let ids: BTreeSet<_> = elements.iter().filter(|(id, e)| look.shows(*id) && can_cover(m, e, level, range)).map(|(id, _)| *id).collect();
    let scene = Scene::new_among_cancellable(m, Some(&ids), &|| false);
    let mut covers: Vec<_> = scene
        .iter()
        .flat_map(|scene| scene.opaque_in_section(look))
        .filter_map(|(id, t)| {
            let on_roof = m.elements.get(id).is_some_and(|e| own_roof(e, level));
            let high = if on_roof { f64::INFINITY } else { range.cut };
            let cover = Surface::from_triangle(t, range.depth - TOL..=high, crop)?;
            covered(cover.bounds).then_some((cover, on_roof))
        })
        .collect();
    // A solid cut across by the plan hides below its cut even if its entire top is overhead.
    covers.extend(
        cuts.iter()
            .filter(|(_, ring)| covered(bounds(ring)))
            .flat_map(|(_, ring)| convex_pieces(ring))
            .filter_map(|ring| Surface::new(ring, Plane::flat(range.cut)))
            .map(|cover| (cover, false)),
    );
    let visible = patches
        .into_iter()
        .filter_map(|patch| {
            let mut fill = Vec::new();
            let mut top = f64::NEG_INFINITY;
            for surface in patch.surfaces {
                let mut pieces = vec![surface.ring];
                for (other, roof) in covers.iter().filter(|(other, _)| overlaps(surface.bounds, other.bounds)) {
                    // More than a millimetre in front, consistent with survey occlusion in sections.
                    let mut hiding = geom::clip(&other.ring, |p| other.plane.at(p) - surface.plane.at(p) - 1.0);
                    if *roof && !patch.own_roof {
                        hiding = geom::clip(&hiding, |p| range.cut - other.plane.at(p));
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
                for ring in pieces {
                    top = ring.iter().map(|&p| surface.plane.at(p)).fold(top, f64::max);
                    fill.push(ring);
                }
            }
            if fill.is_empty() {
                return None;
            }
            let lines = visible_outline(patch.outline, patch.holes, &fill);
            Some((patch.id, Seen { fill, lines }, !patch.own_roof && range.under(top)))
        })
        .collect();
    Areas { visible }
}

/// Keep only the parts of each original outline edge that border a visible fill piece.
fn visible_outline(outline: &[P2], holes: &[Vec<P2>], fill: &[Vec<P2>]) -> Vec<(Vec<P2>, bool)> {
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
        for (a, b) in geom::ring_edges(ring) {
            let segment = bounds(&[a, b]);
            let mut spans: Vec<_> = pieces
                .iter()
                .filter(|(bounds, _)| overlaps(*bounds, segment))
                .filter_map(|(_, edges)| crate::survey_area::inside(a, b, edges))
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
