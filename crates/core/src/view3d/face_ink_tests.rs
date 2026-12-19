use serde_json::json;

use super::{Camera, EDGE, Look, Scene};
use crate::engine::Session;

#[test]
fn face_ink_grid_preserves_welds_including_neighbours_across_block_boundaries() {
    let mut regular = std::collections::HashMap::new();
    let mut indexed = std::collections::HashMap::new();
    let mut occupied = std::collections::HashSet::new();
    for cell in -12..=12 {
        for offset in [0, 1, 126, 128, 127, 129, 130, 131, 255, 254, 0] {
            let x: i64 = cell * 256 + offset;
            for q in [[x, 0, 0], [x, x, x], [x, 128, -x], [0, -x, x], [x, 1, 0]] {
                let p = q.map(|v| v as f64 * 1e-3);
                assert_eq!(super::welded(&mut regular, None, q, p), super::welded(&mut indexed, Some(&mut occupied), q, p));
            }
        }
    }
    assert_eq!(regular, indexed);
}

#[test]
fn full_face_ink_preserves_visible_host_edges() {
    let mut s = Session::new();
    let wall = s.execute("wall", &json!({"points": [[0, 0], [6000, 0]], "height": 3000})).unwrap()["ids"][0].as_u64().unwrap();
    // The pier's edges occlude the marked wall and must survive the fill as well.
    s.execute("wall", &json!({"points": [[3600, 700], [4200, 700]], "height": 2400})).unwrap();
    s.execute("graphics", &json!({"view": "{3D}", "hide": ["levels"]})).unwrap();
    let baseline = Scene::new(&s.model);
    let ink = [207, 53, 79];
    s.execute("line_style", &json!({"name": "Survey ink", "pen": 8, "color": ink})).unwrap();
    let marked = s
        .execute(
            "face_linework",
            &json!({
                "host": wall,
                "face": "exterior",
                "style": "Survey ink",
                "fill": "Solid fill",
                "curves": [{"points": [[0, 0], [6000, 0], [6000, 3000], [0, 3000]], "closed": true}]
            }),
        )
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    let scene = Scene::new(&s.model);
    for (style, edges, silhouette) in [("shaded", true, 0), ("hidden_line", false, 0), ("shaded", false, 5)] {
        s.execute("visual_style", &json!({"view": "{3D}", "style": style})).unwrap();
        s.execute("graphic_display_options", &json!({"view": "{3D}", "edges": edges, "silhouette": silhouette})).unwrap();
        let look = Look::of_3d(&s.model);
        let cam = baseline.fit_in(75.0, 12.0, 640, 480, &look);
        for cam in [cam, Camera { lens: Some(super::LENS), ..cam }] {
            let bare = baseline.render_in(&cam, &[], &look);
            let drawn = scene.render_in(&cam, &[], &look);
            let on_edge = |p: &[u8]| p[..3] == [EDGE.0, EDGE.1, EDGE.2];
            let mut covered = 0;
            for (k, (original, with_ink)) in bare.rgba.as_chunks::<4>().0.iter().zip(drawn.rgba.as_chunks::<4>().0).enumerate() {
                assert_eq!(on_edge(original), on_edge(with_ink), "{style}, silhouette {silhouette}, pixel {k}");
                if on_edge(with_ink) && drawn.pick((k % 640) as f64 + 0.5, (k / 640) as f64 + 0.5) == Some(marked) {
                    covered += 1;
                }
            }
            assert!(covered > 10, "the test needs edges under a pickable decal, got {covered}");
            assert!(drawn.rgba.as_chunks::<4>().0.iter().any(|p| p[..3] == ink));
        }
    }
}

#[test]
fn touching_face_ink_strokes_do_not_add_a_pickable_wireframe_seam() {
    let mut s = Session::new();
    let wall = s.execute("wall", &json!({"points": [[0, 0], [6000, 0]], "height": 3000})).unwrap()["ids"][0].as_u64().unwrap();
    let curves: Vec<_> = (0..2048)
        .map(|i| {
            let x = 500 + (i % 128) * 30;
            let y = 1200 + (i / 128) * 75;
            json!({"points": [[x, y], [x + 30, y]]})
        })
        .collect();
    let id = s.execute("face_linework", &json!({"host": wall, "face": "exterior", "style": "Thin Lines", "curves": curves})).unwrap()["id"]
        .as_u64()
        .unwrap();
    let scene = Scene::new(&s.model);
    let Some(crate::model::Element::FaceLinework(drawing)) = s.model.elements.get(id) else { panic!("missing face ink") };
    let (_, triangles, incomplete) = crate::render::face_linework::decal(&s.model, drawing).unwrap();
    assert!(!incomplete);
    assert_eq!(scene.tris.iter().filter(|t| t.owner == id).map(|t| t.p).collect::<Vec<_>>(), triangles);

    let cam = Camera {
        azimuth: 90.0,
        elevation: 0.0,
        scale: 2.0,
        target: [530.0, 100.0, 1200.0],
        width: 320,
        height: 240,
        lens: None,
        oblique: None,
    };
    let at = (160.5, 120.5);
    let shaded = Look::of_3d(&s.model);
    assert_eq!(scene.render_in(&cam, &[], &shaded).pick(at.0, at.1), Some(id));
    assert!(scene.ink_planes.get().is_none());
    assert!(scene.needs_ink_picking());
    let hover = scene.preview_face_at(&cam, at, &shaded).unwrap();
    assert!(hover.tris.is_empty());
    assert_eq!(scene.surface_point_at(&cam, at, &shaded), Some(hover.at));
    assert!(scene.ink_planes.get().is_none());
    scene.prepare_ink_picking();
    assert!(!scene.needs_ink_picking());
    let picked = scene.face_at(&cam, at, &shaded).unwrap();
    assert_eq!((hover.owner, hover.at, hover.normal), (picked.owner, picked.at, picked.normal));
    assert_eq!(scene.preview_face_at(&cam, at, &shaded).unwrap(), picked);
    assert_eq!(picked.owner, id);
    assert_eq!(picked.tris.len(), 256);
    assert!(scene.ink_planes.get().unwrap().is_some());
    s.execute("visual_style", &json!({"view": "{3D}", "style": "wireframe"})).unwrap();
    let wireframe = Look::of_3d(&s.model);
    assert_eq!(scene.render_in(&cam, &[], &wireframe).pick(at.0, at.1), None);
    assert_eq!(super::gpu::Mesh::new(&scene, &wireframe).unwrap().pick(&cam, &[], at.0, at.1), None);
}
