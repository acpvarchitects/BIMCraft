use serde_json::{Value, json};

use super::geometry;
use crate::curves::Curve;
use crate::engine::Session;
use crate::face::FaceId;
use crate::face_linework::FaceLinework;
use crate::geom::P2;
use crate::graphics::{Detail, Look};
use crate::model::{Element, Id};
use crate::render::{self, Prim};
use crate::view3d::{Scene, gpu::Mesh};

fn run(s: &mut Session, command: &str, p: Value) -> Id {
    let r = s.execute(command, &p).unwrap();
    r["id"].as_u64().or_else(|| r["ids"][0].as_u64()).unwrap_or_default()
}

fn linework(s: &Session, host: Id, face: FaceId, curves: Vec<Curve>) -> FaceLinework {
    FaceLinework { host: s.model.guid(host), face, curves, style: crate::lines::MEDIUM.into(), fill: None, detail: Detail::Coarse }
}

#[test]
fn curved_wall_strokes_follow_the_face_and_stop_at_its_boundaries_and_opening() {
    let mut s = Session::new();
    let wall = run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 180, "height": 3000}));
    run(&mut s, "type", json!({"category": "window", "name": "Opening", "width": 1000, "height": 1000, "sill": 900}));
    run(&mut s, "window", json!({"wall": wall, "offset": 3000, "type": "Opening"}));
    let a = linework(&s, wall, FaceId::Exterior, vec![Curve::line(P2(-700.0, 1250.0), P2(8000.0, 1250.0))]);
    let chart = s.model.face_chart(a.host, a.face).unwrap();
    let g = geometry(&s.model, &a, 100.0);
    assert_eq!(g.strokes.len(), 2);
    assert!(g.strokes.iter().all(|p| p.len() > 5));
    for p in g.strokes.iter().flatten() {
        assert!(((p[0] - 2000.0).hypot(p[1]) - 1900.0).abs() < 1e-6);
        assert!((p[2] - 1250.0).abs() < 1e-6);
    }
    let start = chart.uv(g.strokes[0][0]);
    let end = chart.uv(*g.strokes[1].last().unwrap());
    assert!(start.0.abs() < 1e-6 && (end.0 - 2000.0 * std::f64::consts::PI).abs() < 1e-6);
    assert!(chart.uv(*g.strokes[0].last().unwrap()).0 < 3000.0 && chart.uv(g.strokes[1][0]).0 > 3000.0);
}

#[test]
fn a_round_column_seam_keeps_the_stroke_and_solid_fill_on_both_sides() {
    let mut s = Session::new();
    let column = run(&mut s, "column", json!({"at": [0, 0], "type": "Round 300", "height": 2500}));
    let p = [P2(-100.0, 500.0), P2(100.0, 500.0), P2(100.0, 1000.0), P2(-100.0, 1000.0)];
    let mut a = linework(&s, column, FaceId::Side(0), crate::geom::ring_edges(&p).map(|(a, b)| Curve::line(a, b)).collect());
    a.fill = s.model.fill_patterns.iter().find(|(_, p)| p.is_solid()).map(|(name, _)| name.clone());
    assert!(a.fill.is_some());
    let g = geometry(&s.model, &a, 100.0);
    for points in [&g.strokes.iter().flatten().copied().collect::<Vec<_>>(), &g.fill.iter().flatten().copied().collect::<Vec<_>>()] {
        assert!(points.iter().any(|p| p[1] > 0.1) && points.iter().any(|p| p[1] < -0.1), "{points:?}");
        assert!(points.iter().all(|p| (p[0].hypot(p[1]) - 150.0).abs() < 1e-6 && p[0] > 100.0));
    }
    let chart = s.model.face_chart(a.host, a.face).unwrap();
    let id = s.model_mut().insert(Element::FaceLinework(a));
    let scene = Scene::new(&s.model);
    let look = Look::of_3d(&s.model);
    let cam = scene.fit_in(0.0, 0.0, 800, 700, &look);
    let mesh = Mesh::new(&scene, &look).unwrap();
    let img = scene.render_in(&cam, &[], &look);
    for u in [-50.0, 50.0] {
        let (x, y, _) = cam.project(chart.point(P2(u, 750.0)));
        assert_eq!(img.pick(x, y), Some(id));
        assert_eq!(mesh.pick(&cam, &[], x, y).map(|h| h.id), Some(id));
    }
}

#[test]
fn elevation_hatching_obeys_the_sketch_hole_host_opening_and_foreground() {
    let mut s = Session::new();
    let wall = run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000}));
    run(&mut s, "type", json!({"category": "window", "name": "Opening", "width": 1000, "height": 1200, "sill": 600}));
    run(&mut s, "window", json!({"wall": wall, "offset": 3000, "type": "Opening"}));
    run(&mut s, "wall", json!({"points": [[4400, 900], [4900, 900]], "height": 3000}));
    let view = run(&mut s, "elevation", json!({"on": wall, "at": [3000, 3000]}));
    let rings = [
        [P2(400.0, 300.0), P2(5500.0, 300.0), P2(5500.0, 2200.0), P2(400.0, 2200.0)],
        [P2(900.0, 700.0), P2(1700.0, 700.0), P2(1700.0, 1550.0), P2(900.0, 1550.0)],
    ];
    let curves = rings.iter().flat_map(|r| crate::geom::ring_edges(r)).map(|(a, b)| Curve::line(a, b)).collect();
    let mut a = linework(&s, wall, FaceId::Exterior, curves);
    s.model_mut().fill_patterns.insert(
        "Horizontal Model".into(),
        crate::fills::FillPattern {
            target: crate::fills::Target::Model,
            lines: vec![crate::fills::HatchLine::simple(0.0, 150.0)],
            drawn: None,
        },
    );
    a.fill = Some("Horizontal Model".into());
    let id = s.model_mut().insert(Element::FaceLinework(a));
    let at = render::section_fit(&s.model, view, 1200, 850);
    let frame = crate::survey_area::Frame::of(&s.model.section_geometry(view).unwrap());
    let drawing = render::section(&s.model, view, at);
    let horizontal = drawing.prims.iter().zip(&drawing.owners).filter_map(|(p, owner)| match p {
        Prim::Line { pts, .. } if *owner == Some(id) && pts.first()?.1 == pts.last()?.1 => Some(pts),
        _ => None,
    });
    let y = at.px(frame.seen([0.0, 100.0, 1200.0])).1;
    let at_x = |x| at.px(frame.seen([x, 100.0, 1200.0])).0;
    let on = horizontal.filter(|pts| (pts[0].1 - y).abs() < 0.1).collect::<Vec<_>>();
    let passes = |x| {
        let px = at_x(x);
        on.iter().any(|pts| pts.windows(2).any(|p| px > p[0].0.min(p[1].0) && px < p[0].0.max(p[1].0)))
    };
    assert!(passes(2000.0) && passes(4100.0) && passes(5200.0), "{on:?}");
    assert!(!passes(1250.0) && !passes(3000.0) && !passes(4650.0), "{on:?}");
}

#[test]
fn section_elevation_and_3d_pick_linework_and_respect_detail_and_host_visibility() {
    let mut s = Session::new();
    let wall = run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000}));
    let elevation = run(&mut s, "elevation", json!({"on": wall, "at": [3000, 3000]}));
    let section = run(&mut s, "section", json!({"start": [6000, 3000], "end": [0, 3000]}));
    let mut a = linework(&s, wall, FaceId::Exterior, vec![Curve::line(P2(900.0, 1200.0), P2(5100.0, 1200.0))]);
    a.detail = Detail::Fine;
    let ink = [37, 75, 136];
    s.model_mut().line_styles.get_mut(&a.style).unwrap().color = ink;
    let id = s.model_mut().insert(Element::FaceLinework(a));
    let point = [3000.0, 100.0, 1200.0];
    for view in [elevation, section] {
        let at = render::section_fit(&s.model, view, 1100, 750);
        let draw = |s: &Session| render::section(&s.model, view, at);
        let section = s.model.section_geometry(view).unwrap();
        let pixel = at.px(crate::survey_area::Frame::of(&section).seen(point));
        let d = draw(&s);
        assert!(d.prims.iter().zip(&d.owners).any(|(prim, owner)| *owner == Some(id) && matches!(prim, Prim::Line { .. })));
        assert_eq!(d.pick(pixel, 3.0), Some(id));
        run(&mut s, "detail", json!({"view": view, "detail": "medium"}));
        assert!(!draw(&s).owners.contains(&Some(id)));
        run(&mut s, "detail", json!({"view": view, "detail": "fine"}));
        run(&mut s, "graphics", json!({"view": view, "hide_elements": [wall]}));
        assert!(!draw(&s).owners.contains(&Some(id)));
    }
    let scene = Scene::new(&s.model);
    let look = Look::of_3d(&s.model);
    let cam = scene.fit_in(90.0, 0.0, 900, 600, &look);
    let (x, y, _) = cam.project(point);
    assert_eq!(scene.render_in(&cam, &[], &look).pick(x, y), Some(id));
    assert_eq!(Mesh::new(&scene, &look).unwrap().pick(&cam, &[], x, y).map(|h| h.id), Some(id));
    run(&mut s, "visual_style", json!({"view": "{3D}", "style": "hidden_line"}));
    let hidden_line = Look::of_3d(&s.model);
    let image = scene.render_in(&cam, &[], &hidden_line);
    assert!(image.rgba.as_chunks::<4>().0.iter().any(|px| px[..3] == ink));
    let mesh = Mesh::new(&scene, &hidden_line).unwrap();
    assert!(mesh.vertices.iter().any(|v| v.plane == u32::MAX - 1 && v.color.to_le_bytes()[..3] == ink));
    run(&mut s, "detail", json!({"view": "{3D}", "detail": "medium"}));
    let coarse = Look::of_3d(&s.model);
    assert_ne!(Mesh::new(&scene, &coarse).unwrap().pick(&cam, &[], x, y).map(|h| h.id), Some(id));
    run(&mut s, "detail", json!({"view": "{3D}", "detail": "fine"}));
    run(&mut s, "graphics", json!({"view": "{3D}", "hide": ["wall"]}));
    let hidden_host = Look::of_3d(&s.model);
    assert_ne!(scene.render_in(&cam, &[], &hidden_host).pick(x, y), Some(id));
    assert_ne!(Mesh::new(&scene, &hidden_host).unwrap().pick(&cam, &[], x, y).map(|h| h.id), Some(id));
}
