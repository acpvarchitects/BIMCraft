//! Vector drawings in a curved face's developed coordinates.

use super::face_linework::{self, PatchClip};
use super::{Drawing, INK, Rgb, View};
use crate::face::Chart;
use crate::geom::{self, P2, Region};
use crate::graphics::{Detail, SCALES, colour_fill::NOT_SET};
use crate::model::{Element, Id, Model};
use crate::pen::Pen;
use crate::sheet::DENSITY;
use crate::unrolled::{Facing, MarkClip, seam_segments};

const MARGIN: f64 = 20.0;
const MAX_AREA_EDGES: usize = 131_072;

/// Draw the face at 1 : `scale` with the original chart's station mapped to the true
/// length along the surface. The drawing's view converts between face-on millimetres
/// and paper pixels. `skip` hides an element while it is being edited.
pub fn draw(m: &Model, chart: &Chart, scale: f64, detail: Detail, skip: Option<Id>) -> Drawing {
    let scale = if SCALES.contains(&scale) { scale } else { m.units.default_scale() };
    let station_scale = chart.station_scale();
    let chart = chart.clone().developed();
    let facing = Facing::of(&chart);
    let project = |p| facing.map(p);
    let triangle = |t: [P2; 3]| t.map(project).to_vec();
    let pixels = DENSITY / scale;
    let [lo, hi] = if chart.outline.iter().all(Vec::is_empty) {
        [P2(0.0, 0.0); 2]
    } else {
        face_linework::bounds(chart.outline.iter().flatten().copied())
    };
    let side = |length: f64| length.mul_add(pixels, 2.0 * MARGIN).ceil() as u32;
    let (width, height) = (side(hi.0 - lo.0), side(hi.1 - lo.1));
    let center = project((lo + hi) * 0.5);
    let view = View { scale: pixels, cx: center.0, cy: center.1, width, height, angle: 0.0 };
    let mut d = Drawing::new(view);
    d.weights = m.line_weights().at(scale);
    d.detail = detail;
    let clip = PatchClip::unrolled(&chart);
    let markings = MarkClip::new(&chart);
    let mut incomplete = super::face_image::unrolled(&mut d, m, &chart, &clip, skip, station_scale, project);

    for id in m.rare("surveyarea") {
        let Some(Element::SurveyArea(area)) = m.elements.get(id) else { continue };
        if Some(id) == skip || area.host != chart.element || area.face != chart.face {
            continue;
        }
        let mapped = |ring: &[P2]| ring.iter().map(|p| P2(p.0 * station_scale, p.1)).collect::<Vec<_>>();
        if matches!(area.kind, crate::survey_area::SurveyKind::Crack(_)) {
            d.own(Some(id));
            let pen = m.object_style("surveyarea").projection;
            for w in mapped(&area.outline).windows(2) {
                for edge in markings.segment([w[0], w[1]]) {
                    d.line(&edge.map(project), pen, INK, false);
                }
            }
            continue;
        }
        let region = Region { outer: mapped(&area.outline), holes: area.holes.iter().map(|ring| mapped(ring)).collect() };
        let patch = clip.region(&region);
        incomplete |= patch.incomplete;
        let [r, g, b] = NOT_SET;
        d.own(Some(id));
        d.fill(&patch.triangles.into_iter().map(triangle).collect::<Vec<_>>(), Rgb(r, g, b));
        let pen = m.object_style("surveyarea").projection;
        let edges = std::iter::once(&region.outer)
            .chain(&region.holes)
            .flat_map(|r| geom::ring_edges(r))
            .flat_map(|(a, b)| markings.segment([a, b]));
        for (i, edge) in edges.take(MAX_AREA_EDGES + 1).enumerate() {
            if i == MAX_AREA_EDGES {
                incomplete = true;
                break;
            }
            d.line(&edge.map(project), pen, INK, false);
        }
    }

    let host = m.elements.id(chart.element);
    if host != skip {
        let pen = m.elements.get(chart.element).map_or(Pen::PROJECTION, |e| m.object_style_of(e).projection);
        d.own(host);
        for &(a, b) in markings.edges() {
            d.line(&[project(a), project(b)], pen, INK, false);
        }
        for (a, b) in seam_segments(&chart) {
            d.dashed(&[project(a), project(b)], pen, INK, false);
        }
    }

    for id in m.rare("facelinework") {
        let Some(Element::FaceLinework(linework)) = m.elements.get(id) else { continue };
        if Some(id) == skip || linework.host != chart.element || linework.face != chart.face || detail < linework.detail {
            continue;
        }
        let drawing = linework.at_scale(station_scale);
        let (strokes, clipped) = drawing.clipped_strokes(&chart);
        let mut strokes = markings.paths(strokes);
        for p in strokes.iter_mut().flatten() {
            *p = project(*p);
        }
        incomplete |= clipped;
        let mut fill = Vec::new();
        let mut hatch = Vec::new();
        if let Some((pattern, region)) = face_linework::fill_region(m, &drawing) {
            if pattern.is_solid() {
                let patch = clip.region(&region);
                incomplete |= patch.incomplete;
                fill = patch.triangles.into_iter().map(triangle).collect();
            } else if let Some(lines) = face_linework::hatch(pattern, region, scale) {
                hatch.extend(
                    lines.into_iter().flat_map(|line| markings.segment(line)).map(|edge| edge.map(project)).take(MAX_AREA_EDGES + 1),
                );
                if hatch.len() > MAX_AREA_EDGES {
                    incomplete = true;
                    hatch.truncate(MAX_AREA_EDGES);
                }
            } else {
                incomplete = true;
            }
        }
        face_linework::paint(&mut d, m, id, &drawing, &strokes, &hatch, &fill);
    }
    d.own(None);
    d.weigh(|_| false);
    if incomplete {
        d.notes.push("Some face markings are too complex to show in full.".into());
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Session;
    use crate::face::FaceId;
    use crate::render::Prim;
    use crate::snap::{Kind, Snaps};
    use crate::unrolled::{snap, snap_segments};
    use serde_json::{Value, json};

    fn run(s: &mut Session, command: &str, params: Value) -> Id {
        let reply = s.execute(command, &params).unwrap();
        reply["id"].as_u64().or_else(|| reply["ids"][0].as_u64()).unwrap()
    }

    #[test]
    fn arc_elevation_keeps_developed_stations_openings_and_detail_visibility() {
        let mut s = Session::new();
        let host = run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 30, "height": 3000}));
        s.execute("type", &json!({"category": "window", "name": "Arch opening", "width": 1000, "height": 1000, "sill": 900})).unwrap();
        run(&mut s, "window", json!({"wall": host, "offset": 2000, "type": "Arch opening"}));
        let curves = json!([{"points": [[800, 600], [2800, 600], [2800, 1800], [800, 1800]], "closed": true}]);
        let id = run(
            &mut s,
            "face_linework",
            json!({"host": host, "face": "exterior", "style": "Thin Lines", "fill": "Solid fill", "detail": "fine", "curves": curves}),
        );
        let chart = s.model.face_chart(s.model.guid(host), FaceId::Exterior).unwrap();
        let d = draw(&s.model, &chart, 50.0, Detail::Fine, None);
        let k = chart.station_scale();
        let px = |u: f64, v| d.view.px(P2(-u * k, v));
        assert_eq!(d.view.scale, DENSITY / 50.0);
        assert_eq!(d.pick(px(1000.0, 700.0), 0.0), Some(id));
        assert_eq!(d.pick(px(2000.0, 1200.0), 0.0), None);
        assert_eq!(d.pick(px(0.0, 2000.0), 1.0), Some(host));
        let [opening] = chart.openings.as_slice() else { panic!("expected one window opening") };
        for (a, b) in geom::ring_edges(opening) {
            let mid = (a + b) * 0.5;
            assert!(d.pick_all(px(mid.0, mid.1), 0.5).contains(&host));
        }
        assert!(!d.prims.iter().any(|p| matches!(p, Prim::Image { .. })));
        assert!(!draw(&s.model, &chart, 50.0, Detail::Coarse, None).owners.contains(&Some(id)));
        assert!(!draw(&s.model, &chart, 50.0, Detail::Fine, Some(id)).owners.contains(&Some(id)));

        let u_max = face_linework::bounds(chart.outline.iter().flatten().copied())[1].0;
        let mut separated = chart.clone();
        let ring = |x0, x1| vec![P2(x0, 0.0), P2(x1, 0.0), P2(x1, 3000.0), P2(x0, 3000.0)];
        separated.outline = vec![ring(0.0, 1100.0), ring(1400.0, u_max)];
        let separated = draw(&s.model, &separated, 50.0, Detail::Fine, None);
        assert_eq!(d.pick(px(1250.0, 800.0), 0.0), Some(id));
        assert_eq!(separated.pick(separated.view.px(P2(-1250.0 * k, 800.0)), 0.0), None);
    }

    #[test]
    fn arc_elevation_draws_only_the_material_edges_around_a_door() {
        let mut s = Session::new();
        let host = run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 30, "height": 3000}));
        s.execute("type", &json!({"category": "door", "name": "Door opening", "width": 1000, "height": 2100})).unwrap();
        run(&mut s, "door", json!({"wall": host, "offset": 2000, "type": "Door opening"}));
        let mut chart = s.model.face_chart(s.model.guid(host), FaceId::Exterior).unwrap();
        let k = chart.station_scale();
        let at = |d: &Drawing, u: f64, v| d.view.px(P2(-u * k, v));
        let d = draw(&s.model, &chart, 50.0, Detail::Fine, None);
        assert_eq!(d.pick(at(&d, 1000.0, 0.0), 0.5), Some(host));
        assert_eq!(d.pick(at(&d, 2000.0, 0.0), 0.5), None);
        assert_eq!(d.pick(at(&d, 1500.0, 1000.0), 0.5), Some(host));

        let u_max = face_linework::bounds(chart.outline.iter().flatten().copied())[1].0;
        let ring = |x0, x1| vec![P2(x0, 0.0), P2(x1, 0.0), P2(x1, 3000.0), P2(x0, 3000.0)];
        chart.outline = vec![ring(0.0, 1700.0), ring(2300.0, u_max)];
        let d = draw(&s.model, &chart, 50.0, Detail::Fine, None);
        assert_eq!(d.pick(at(&d, 1600.0, 2100.0), 0.5), Some(host));
        assert_eq!(d.pick(at(&d, 2000.0, 2100.0), 0.5), None);
        assert_eq!(d.pick(at(&d, 2400.0, 2100.0), 0.5), Some(host));
        assert_eq!(d.pick(at(&d, 1700.0, 1000.0), 0.5), None);
        assert_eq!(d.pick(at(&d, 1700.0, 2500.0), 0.5), Some(host));
    }

    #[test]
    fn arc_elevation_clips_markings_at_a_door_threshold_and_keeps_the_jamb() {
        let mut s = Session::new();
        let host = run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 30, "height": 3000}));
        s.execute("type", &json!({"category": "door", "name": "Door opening", "width": 1000, "height": 2100})).unwrap();
        run(&mut s, "door", json!({"wall": host, "offset": 2000, "type": "Door opening"}));
        let strokes = run(
            &mut s,
            "face_linework",
            json!({"host":host,"face":"exterior","style":"Thin Lines",
                "curves":[{"start":[1000,0],"end":[3000,0]},{"start":[1500,200],"end":[1500,900]}]}),
        );
        let survey =
            run(&mut s, "survey_area", json!({"host":host,"face":"exterior","outline":[[1000,0],[3000,0],[3000,1000],[1000,1000]]}));
        let chart = s.model.face_chart(s.model.guid(host), FaceId::Exterior).unwrap();
        let d = draw(&s.model, &chart, 50.0, Detail::Fine, None);
        let at = |u, v| P2(u * chart.station_scale(), v);
        let ids = |p| d.pick_all(d.view.px(Facing::of(&chart).map(p)), 0.5);
        let snaps = snap_segments(&s.model, &chart, None, Detail::Fine);
        let nearest = Snaps::only(Kind::Nearest);
        for id in [strokes, survey] {
            assert!(ids(at(1200.0, 0.0)).contains(&id));
            assert!(!ids(at(2000.0, 0.0)).contains(&id));
        }
        assert!(ids(at(1500.0, 500.0)).contains(&strokes));
        assert!(snap(&snaps, at(2000.0, 0.0), 5.0, &nearest).is_none());
        assert!(snap(&snaps, at(1500.0, 500.0), 5.0, &nearest).is_some());
    }

    #[test]
    fn round_elevation_wraps_marks_and_draws_the_seam_dashed() {
        let mut s = Session::new();
        s.execute("type", &json!({"category": "column", "name": "Round shaft", "width": 1000, "round": true})).unwrap();
        let host = run(&mut s, "column", json!({"at": [0, 0], "height": 3000, "type": "Round shaft"}));
        let face = s.model.face_chart(s.model.guid(host), FaceId::Side(0)).unwrap();
        let period = face.period().unwrap();
        let ring = |u0, v0, u1, v1| [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
        let area = run(
            &mut s,
            "survey_area",
            json!({"host": host, "face": {"side": 0},
            "outline": ring(period - 200.0, 500.0, period + 200.0, 1100.0), "holes": [ring(period - 60.0, 700.0, period + 60.0, 900.0)]}),
        );
        let id = run(
            &mut s,
            "face_linework",
            json!({"host": host, "face": {"side": 0}, "style": "Thin Lines",
            "curves": [{"start": [period - 160.0, 1500.0], "end": [period + 160.0, 1500.0]}]}),
        );
        let d = draw(&s.model, &face, 20.0, Detail::Fine, None);
        let at = |u, v| d.view.px(P2(u, v));
        for u in [120.0, period - 120.0] {
            assert_eq!(d.pick(at(u, 800.0), 0.0), Some(area));
            assert_eq!(d.pick(at(u, 1500.0), 0.5), Some(id));
        }
        assert_eq!(d.pick(at(30.0, 800.0), 0.0), None);
        assert_eq!(d.pick(at(period - 30.0, 800.0), 0.0), None);
        assert_eq!(d.pick(at(period * 0.5, 1500.0), 0.5), None);
        let x = at(period, 0.0).0;
        assert!(d.prims.iter().zip(&d.owners).any(|(prim, &owner)| {
            owner == Some(host) && matches!(prim, Prim::Line { pts, dash: Some(_), .. } if pts.iter().all(|p| p.0 == x))
        }));
        assert!(super::super::svg(&d).contains("stroke-dasharray"));
    }

    #[test]
    fn round_elevation_draws_and_snaps_markings_along_both_copies_of_the_seam() {
        let mut s = Session::new();
        s.execute("type", &json!({"category": "column", "name": "Round shaft", "width": 1000, "round": true})).unwrap();
        let host = run(&mut s, "column", json!({"at": [0, 0], "height": 3000, "type": "Round shaft"}));
        let face = s.model.face_chart(s.model.guid(host), FaceId::Side(0)).unwrap();
        let period = face.period().unwrap();
        let line = run(
            &mut s,
            "face_linework",
            json!({"host":host,"face":{"side":0},"style":"Thin Lines",
                "curves":[{"start":[period,1300],"end":[period,1800]}]}),
        );
        let area = run(&mut s, "survey_area", json!({"host":host,"face":{"side":0},"outline":[[0,500],[200,500],[200,900],[0,900]]}));
        let d = draw(&s.model, &face, 20.0, Detail::Fine, None);
        let snaps = snap_segments(&s.model, &face, None, Detail::Fine);
        let nearest = Snaps::only(Kind::Nearest);
        for u in [0.0, period] {
            for (height, id) in [(700.0, area), (1500.0, line)] {
                let at = P2(u, height);
                assert!(d.pick_all(d.view.px(at), 0.5).contains(&id));
                assert!(snap(&snaps, at, 5.0, &nearest).is_some());
            }
            assert!(snap(&snaps, P2(u, 2100.0), 5.0, &nearest).is_none());
        }
    }
}
