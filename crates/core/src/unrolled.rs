//! A session view of a curved face laid flat in millimetres.

use crate::face::{Chart, FaceId, Surface};
use crate::face_linework::{FaceRect, clip_segment};
use crate::geom::{self, P2};
use crate::graphics::Detail;
use crate::model::{Element, Guid, Id, Model};
use crate::snap::{self, Kind, Reach, Snaps};
use crate::view3d::P3;

/// The ordered faces of an unrolled elevation. One curved wall side or round column side is supported today.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unrolled {
    faces: Vec<(Guid, FaceId)>,
}

impl Unrolled {
    pub fn new(m: &Model, host: Guid, face: FaceId) -> Option<Self> {
        let host = m.elements.guid(host)?;
        let view = Self { faces: vec![(host, face)] };
        view.chart(m)?;
        Some(view)
    }

    /// The original face chart, worked out again after model changes. Its wall coordinates are location-line stations.
    pub fn chart(&self, m: &Model) -> Option<Chart> {
        let (host, face) = self.face();
        let chart = m.face_chart(host, face)?;
        let supported = match (&chart.surface, m.elements.get(host)) {
            (Surface::Side { axis, .. }, Some(Element::Wall(_))) => axis.arc().is_some(),
            (Surface::Round { .. }, Some(Element::Column(_) | Element::StructuralColumn(_))) => true,
            _ => false,
        };
        let span = width(&chart);
        (supported && span.is_finite() && span > 0.0).then_some(chart)
    }

    /// The face opened by this view.
    pub fn face(&self) -> (Guid, FaceId) {
        self.faces[0]
    }
}

/// The width of one continuous unrolling of the chart, measured along the actual face.
pub fn width(chart: &Chart) -> f64 {
    match &chart.surface {
        Surface::Side { axis, k, .. } if axis.arc().is_some() => axis.length() * k,
        Surface::Round { .. } => chart.period().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// Convert stored face coordinates to developed millimetres, preserving the turn of a round face.
pub fn developed_uv(chart: &Chart, stored: P2) -> P2 {
    P2(stored.0 * chart.station_scale(), stored.1)
}

/// Convert a developed point to stored face coordinates, preserving its turn.
pub fn stored_uv(chart: &Chart, developed: P2) -> P2 {
    P2(developed.0 / chart.station_scale(), developed.1)
}

/// Convert sketch input to stored coordinates. On a round face choose the equivalent turn nearest the last stored point.
pub fn stored_uv_near(chart: &Chart, developed: P2, previous_stored: P2) -> P2 {
    let mut stored = stored_uv(chart, developed);
    if let Some(period) = chart.period().filter(|p| p.is_finite() && *p > 0.0) {
        let u = stored.0 + ((previous_stored.0 - stored.0) / period).round() * period;
        if u.is_finite() {
            stored.0 = u;
        }
    }
    stored
}

/// Map developed coordinates back to their point on the live face.
pub fn world_point(chart: &Chart, developed: P2) -> P3 {
    chart.point(stored_uv(chart, developed))
}

/// Distance between two points in the unrolled elevation, in millimetres on the surface.
pub fn distance(a: P2, b: P2) -> f64 {
    a.dist(b)
}

const EDGE_EPS: f64 = 1e-6;

fn on_seam(period: Option<f64>, a: P2, b: P2) -> bool {
    period.is_some_and(|p| [0.0, p].into_iter().any(|u| (a.0 - u).abs() <= EDGE_EPS && (b.0 - u).abs() <= EDGE_EPS))
}

/// Both copies of the round face's cut, for the dashed lines in the elevation.
pub(crate) fn seam_segments(chart: &Chart) -> impl Iterator<Item = (P2, P2)> + '_ {
    chart.outline.iter().flat_map(|r| geom::ring_edges(r)).filter(|&(a, b)| on_seam(chart.period(), a, b))
}

/// The host's outline and the edges of its openings in developed coordinates.
pub fn boundary_segments(chart: &Chart) -> Vec<(P2, P2)> {
    let developed_rings = |rings: &[Vec<P2>]| -> Vec<Vec<P2>> {
        rings
            .iter()
            .map(|r| {
                // Straight top and base edges may have samples at the wall's chord stations.
                geom::corners(r).into_iter().map(|p| developed_uv(chart, p)).collect()
            })
            .collect()
    };
    let outlines = developed_rings(&chart.outline);
    let openings = developed_rings(&chart.openings);
    let edges: Vec<(P2, P2)> =
        outlines.iter().chain(&openings).flat_map(|r| geom::ring_edges(r)).filter(|(a, b)| a.dist(*b) > EDGE_EPS).collect();
    let is_seam = |(a, b)| on_seam(chart.period(), a, b);
    if openings.is_empty() {
        return edges.into_iter().filter(|&edge| !is_seam(edge)).collect();
    }

    // At a door threshold both the opening and the wall outline can share an edge. Split at the opening's ends
    // and keep only edges with material on one side, so the gap cannot attract a snap.
    let material = |p| outlines.iter().any(|r| geom::contains(r, p)) && !openings.iter().any(|r| geom::contains(r, p));
    let mut boundary = Vec::new();
    for &(a, b) in &edges {
        if is_seam((a, b)) {
            continue;
        }
        let d = b - a;
        let length = d.length();
        let length_squared = d.dot(d);
        let n = d.perp() * (4.0 * EDGE_EPS / length);
        let mut cuts = vec![0.0, 1.0];
        for &(c, e) in &edges {
            if a.0.max(b.0) + EDGE_EPS < c.0.min(e.0)
                || c.0.max(e.0) + EDGE_EPS < a.0.min(b.0)
                || a.1.max(b.1) + EDGE_EPS < c.1.min(e.1)
                || c.1.max(e.1) + EDGE_EPS < a.1.min(b.1)
            {
                continue;
            }
            cuts.extend(geom::crossing(a, b, c, e));
            for p in [c, e] {
                let t = (p - a).dot(d) / length_squared;
                if t > 0.0 && t < 1.0 && geom::dist_to_segment(p, a, b) <= EDGE_EPS {
                    cuts.push(t);
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|x, y| (*x - *y).abs() * length <= EDGE_EPS);
        for t in cuts.windows(2) {
            let mid = a + d * ((t[0] + t[1]) * 0.5);
            if material(mid + n) != material(mid - n) {
                boundary.push((a + d * t[0], a + d * t[1]));
            }
        }
    }
    boundary
}

/// Snap geometry from the original chart and its host's visible clipped markings. Omit the marking being edited.
pub fn snap_segments(m: &Model, chart: &Chart, skip: Option<Id>, detail: Detail) -> Vec<(P2, P2)> {
    let mut segments = boundary_segments(chart);
    let k = chart.station_scale();
    let developed = chart.clone().developed();
    let rect = FaceRect::new(&developed);
    for id in m.lookup().referrers(&chart.element).filter(|id| Some(*id) != skip) {
        match m.elements.get(id) {
            Some(Element::SurveyArea(area)) if area.host == chart.element && area.face == chart.face => {
                for ring in std::iter::once(&area.outline).chain(&area.holes) {
                    for (a, b) in geom::ring_edges(ring) {
                        let edge = [developed_uv(chart, a), developed_uv(chart, b)];
                        if rect.is_some_and(|r| r.contains(&edge)) {
                            segments.push((edge[0], edge[1]));
                        } else {
                            segments.extend(clip_segment(&developed, edge).into_iter().map(|[a, b]| (a, b)));
                        }
                    }
                }
            }
            Some(Element::FaceLinework(drawing))
                if drawing.host == chart.element && drawing.face == chart.face && detail >= drawing.detail =>
            {
                for path in drawing.at_scale(k).clipped_paths(&developed) {
                    segments.extend(path.windows(2).map(|p| (p[0], p[1])));
                }
            }
            _ => {}
        }
    }
    segments
}

/// Find the snap under a developed point using the same switches and priorities as a sketch.
pub fn snap(segments: &[(P2, P2)], at: P2, reach: f64, snaps: &Snaps) -> Option<(P2, Kind)> {
    if !at.is_finite() || !reach.is_finite() || reach < 0.0 {
        return None;
    }
    let near: Vec<_> = segments.iter().copied().filter(|(a, b)| geom::dist_to_segment(at, *a, *b) <= reach).collect();
    let found = snap::among(&[], &near, &[], at, Reach { point: reach, line: reach }, &[], false, snaps);
    (found.kind != Kind::Free).then_some((found.at, found.kind))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Session;
    use crate::view3d::{dot, sub};
    use serde_json::{Value, json};

    fn run(s: &mut Session, command: &str, params: Value) -> Value {
        s.execute(command, &params).unwrap_or_else(|e| panic!("{command}: {e}"))
    }

    fn wall(s: &mut Session, arc: f64) -> Id {
        run(s, "wall", json!({"points":[[0,0],[6000,0]],"height":3000,"arc":arc}))["ids"][0].as_u64().unwrap()
    }

    fn distance_3d(a: P3, b: P3) -> f64 {
        let d = sub(a, b);
        dot(d, d).sqrt()
    }

    #[test]
    fn unrolled_arc_width_matches_the_true_face_and_has_only_real_boundary_corners() {
        let mut s = Session::new();
        let id = wall(&mut s, 120.0);
        let host = s.model.guid(id);
        let open = Unrolled::new(&s.model, host, FaceId::Exterior).unwrap();
        assert_eq!(open.face(), (host, FaceId::Exterior));
        let chart = open.chart(&s.model).unwrap();
        let w = width(&chart);
        let samples: Vec<_> = (0..=4096).map(|i| world_point(&chart, P2(w * f64::from(i) / 4096.0, 1000.0))).collect();
        let chords: f64 = samples.windows(2).map(|p| distance_3d(p[0], p[1])).sum();
        assert!((chords - w).abs() < 1.0, "{chords} versus {w}");
        let extents = boundary_segments(&chart);
        assert_eq!(extents.len(), 4);
        let station_sample = developed_uv(&chart, chart.outline[0][1]);
        assert!(snap(&extents, station_sample, 2.0, &Snaps::only(Kind::Endpoint)).is_none());
        let middle = P2(w / 2.0, 0.0);
        let hit = snap(&extents, middle, 2.0, &Snaps::only(Kind::Midpoint));
        assert!(hit.is_some_and(|(p, k)| p.dist(middle) < EDGE_EPS && k == Kind::Midpoint));
        assert!(Unrolled::new(&s.model, host, FaceId::Top).is_none());
        let straight = wall(&mut s, 0.0);
        assert!(Unrolled::new(&s.model, s.model.guid(straight), FaceId::Exterior).is_none());
    }

    #[test]
    fn unrolled_coordinates_and_lift_follow_the_live_host_without_changing_stored_stations() {
        let mut s = Session::new();
        let id = wall(&mut s, -90.0);
        let host = s.model.guid(id);
        let open = Unrolled::new(&s.model, host, FaceId::Interior).unwrap();
        let stored = P2(1200.0, 900.0);
        let area =
            run(&mut s, "survey_area", json!({"host":id,"face":"interior","outline":[stored,[1600,900],[1600,1200],[1200,1200]]}))["id"]
                .as_u64()
                .unwrap();
        let before = open.chart(&s.model).unwrap();
        let old_uv = developed_uv(&before, stored);
        let old_xyz = world_point(&before, old_uv);
        run(&mut s, "type", json!({"category":"wall","name":"Thick masonry","thickness":600}));
        run(&mut s, "modify", json!({"id":id,"type":"Thick masonry"}));
        run(&mut s, "move", json!({"ids":[id],"by":[400,800]}));
        let current = open.chart(&s.model).unwrap();
        let uv = developed_uv(&current, stored);
        assert!((uv.0 - old_uv.0).abs() > 1.0);
        assert!(stored_uv(&current, uv).dist(stored) < EDGE_EPS);
        let xyz = world_point(&current, uv);
        assert!(distance_3d(xyz, old_xyz) > 1.0);
        let Some(Element::SurveyArea(area)) = s.model.elements.get(area) else { panic!("missing survey area") };
        assert_eq!(area.outline[0], stored);
        assert!(distance_3d(xyz, s.model.survey_resolved(area).outline[0]) < EDGE_EPS);
        assert!(distance_3d(xyz, current.clone().developed().point(uv)) < EDGE_EPS);
        run(&mut s, "delete", json!({"ids":[id]}));
        assert!(open.chart(&s.model).is_none());
    }

    #[test]
    fn round_column_seam_keeps_the_traversed_turn_and_excludes_the_cut_from_snaps() {
        let mut s = Session::new();
        run(&mut s, "type", json!({"category":"column","name":"Round masonry","round":true,"width":600}));
        let id = run(&mut s, "column", json!({"at":[2200,500],"type":"Round masonry","angle":27}))["id"].as_u64().unwrap();
        let host = s.model.guid(id);
        let open = Unrolled::new(&s.model, host, FaceId::Side(0)).unwrap();
        let chart = open.chart(&s.model).unwrap();
        let period = chart.period().unwrap();
        assert!((width(&chart) - std::f64::consts::TAU * 300.0).abs() < EDGE_EPS);
        let last = P2(period - 20.0, 1000.0);
        let cursor = P2(30.0, 1000.0);
        let next = stored_uv_near(&chart, cursor, last);
        assert!(next.dist(P2(period + 30.0, 1000.0)) < EDGE_EPS);
        assert!((distance(developed_uv(&chart, last), developed_uv(&chart, next)) - 50.0).abs() < EDGE_EPS);
        assert_eq!(stored_uv(&chart, next), next);
        assert!(distance_3d(world_point(&chart, cursor), world_point(&chart, next)) < EDGE_EPS);
        let boundaries = boundary_segments(&chart);
        assert_eq!(boundaries.len(), 2);
        assert!(snap(&boundaries, P2(0.0, 1000.0), 5.0, &Snaps::only(Kind::Nearest)).is_none());
        let area = run(&mut s, "survey_area", json!({"host":id,"face":{"side":0},"outline":[last,next,[next.0,1100],[last.0,1100]]}))["id"]
            .as_u64()
            .unwrap();
        let junction = P2(10.0, 1000.0);
        let nearest = Snaps::only(Kind::Nearest);
        assert!(snap(&snap_segments(&s.model, &chart, None, Detail::Coarse), junction, 5.0, &nearest).is_some());
        assert!(snap(&snap_segments(&s.model, &chart, Some(area), Detail::Coarse), junction, 5.0, &nearest).is_none());
        run(
            &mut s,
            "face_linework",
            json!({"host":id,"face":{"side":0},"style":"Thin Lines","detail":"fine","curves":[{"start":[200,1400],"end":[400,1400]}]}),
        );
        let line = P2(300.0, 1400.0);
        assert!(snap(&snap_segments(&s.model, &chart, None, Detail::Fine), line, 5.0, &nearest).is_some());
        assert!(snap(&snap_segments(&s.model, &chart, None, Detail::Coarse), line, 5.0, &nearest).is_none());
        assert!(Unrolled::new(&s.model, host, FaceId::Top).is_none());
    }

    #[test]
    fn unrolled_door_opening_has_jamb_snaps_and_a_real_gap_in_the_base() {
        let mut s = Session::new();
        let id = wall(&mut s, 90.0);
        run(&mut s, "type", json!({"category":"door","name":"Opening","width":1000,"height":2100}));
        run(&mut s, "door", json!({"wall":id,"offset":3000,"type":"Opening"}));
        let open = Unrolled::new(&s.model, s.model.guid(id), FaceId::Exterior).unwrap();
        let chart = open.chart(&s.model).unwrap();
        let segments = boundary_segments(&chart);
        let gap = developed_uv(&chart, P2(3000.0, 0.0));
        let jamb = developed_uv(&chart, P2(2500.0, 1000.0));
        let nearest = Snaps::only(Kind::Nearest);
        assert!(snap(&segments, gap, 5.0, &nearest).is_none());
        assert!(snap(&segments, jamb, 5.0, &nearest).is_some_and(|(p, k)| p.dist(jamb) < 0.001 && k == Kind::Nearest));
    }
}
