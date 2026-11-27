use bimcraft_core::engine::Session;
use bimcraft_core::geom::P2;
use bimcraft_core::render::{Prim, View, draw};
use serde_json::json;

#[test]
fn zoomed_plan_chords_stay_within_a_pixel_of_a_cylinder() {
    let mut s = Session::new();
    s.execute(
        "family",
        &json!({"name":"Round","types":{"One":{}},
        "forms":[{"circle":{"centre":[0,0],"radius":20000},"to":700}]}),
    )
    .unwrap();
    let place = s.execute("component", &json!({"family":"Round","at":[0,0]})).unwrap();
    let id = place["id"].as_u64().unwrap();
    let theta = std::f64::consts::PI / 32.0;
    let apex = P2(20000.0 * theta.cos(), 20000.0 * theta.sin());
    for scale in [0.02, 1.0] {
        let view = View { scale, cx: apex.0, cy: apex.1, width: 800, height: 600, angle: 18.0 };
        let d = draw(&s.model, 100000, view);
        let mut visible = 0;
        for (prim, owner) in d.prims.iter().zip(&d.owners) {
            if *owner != Some(id) {
                continue;
            }
            if let Prim::Line { pts, .. } = prim {
                for edge in pts.windows(2) {
                    let (a, b) = (view.mm(edge[0]), view.mm(edge[1]));
                    let mid = (a + b) * 0.5;
                    let p = view.px(mid);
                    if p.0 >= 0.0 && p.0 <= 800.0 && p.1 >= 0.0 && p.1 <= 600.0 {
                        visible += 1;
                        let distance = (20000.0 - mid.length()).abs() * scale;
                        assert!(distance < 1.0, "{distance} pixels at scale {scale}");
                    }
                }
            }
        }
        assert!(visible > 0);
        assert_eq!(d.pick(view.px(apex), 1.0), Some(id));
    }
}

#[test]
fn zoom_refines_the_copy_in_the_window_and_observes_family_edits() {
    use bimcraft_core::family::Family;
    let mut s = Session::new();
    let definition = |r| json!({"types":{"One":{}},"forms":[{"circle":{"centre":[0,0],"radius":r},"to":600}]});
    let mut initial = definition(20000);
    initial["name"] = json!("Disc");
    s.execute("family", &initial).unwrap();
    let mut ids = Vec::new();
    for x in [0, 1_000_000] {
        ids.push(s.execute("component", &json!({"family":"Disc","at":[x,0]})).unwrap()["id"].as_u64().unwrap());
    }
    let view = View { scale: 1.0, cx: 20000.0, cy: 0.0, width: 800, height: 600, angle: 0.0 };
    let edge_counts = |s: &Session, view| {
        let drawing = draw(&s.model, 100000, view);
        ids.iter()
            .map(|id| {
                drawing
                    .prims
                    .iter()
                    .zip(&drawing.owners)
                    .filter(|(p, owner)| **owner == Some(*id) && matches!(p, Prim::Line { .. }))
                    .count()
            })
            .collect::<Vec<_>>()
    };
    let first = edge_counts(&s, view);
    assert!(first[0] > 32);
    assert_eq!(first[1], 32);
    assert_eq!(edge_counts(&s, View { cx: 1_020_000.0, ..view }), [32, first[0]]);
    assert_eq!(edge_counts(&s, View { scale: 0.00001, ..view }), [32, 32]);
    let small: Family = serde_json::from_value(definition(10)).unwrap();
    s.model_mut().families.insert("Disc".into(), small);
    assert_eq!(edge_counts(&s, View { cx: 0.0, ..view }), [32, 32]);
}

#[test]
fn pick_reaches_a_curve_that_bulges_past_the_default_mesh() {
    let mut s = Session::new();
    s.execute("family", &json!({"name":"Round","types":{"One":{}},"forms":[{"circle":{"centre":[0,0],"radius":20000},"to":600}]})).unwrap();
    let id = s.execute("component", &json!({"family":"Round","at":[0,0],"angle":5.625})).unwrap()["id"].as_u64().unwrap();
    // At x=20000 the default polygon is 96 mm shy. The whole view lies beyond its extreme vertex.
    let view = View { scale: 1.0, cx: 20000.0, cy: 0.0, width: 50, height: 100, angle: 0.0 };
    let draw = draw(&s.model, 100000, view);
    assert_eq!(draw.pick(view.px(P2(20000.0, 0.0)), 1.0), Some(id));
}

/// Run the same harness against the base and this branch. Construction is outside the timed loop.
#[test]
#[ignore = "timing comparison; run on a quiet machine with --nocapture"]
fn time_zoomed_plan_of_curved_instances() {
    use std::{hint::black_box, time::Instant};
    let mut s = Session::new();
    s.execute(
        "family",
        &json!({"name":"Round","parameters":[{"name":"R","instance":true,"value":2000}],
        "types":{"One":{}},"forms":[{"circle":{"centre":[0,0],"radius":"R"},"to":600}]}),
    )
    .unwrap();
    let mut ids = std::collections::BTreeSet::new();
    for y in 0..12 {
        for x in 0..12 {
            let result = s.execute("component", &json!({"family":"Round","at":[x*6000,y*6000],"params":{"R":2000+x*12+y}})).unwrap();
            ids.insert(result["id"].as_u64().unwrap());
        }
    }
    let view = View { scale: 0.2, cx: 3000.0, cy: 3000.0, width: 1600, height: 900, angle: 0.0 };
    for shift in [0.0, 0.0, 2400.0, 2400.0, 0.0, 0.0] {
        let at = Instant::now();
        let d = black_box(draw(&s.model, 100000, View { cx: view.cx + shift, ..view }));
        let elapsed = at.elapsed();
        let lines = d
            .prims
            .iter()
            .zip(&d.owners)
            .filter(|(p, id)| matches!(p, Prim::Line { .. }) && id.is_some_and(|id| ids.contains(&id)))
            .count();
        println!("{} instances, x shift {shift} mm, {lines} component edges: {elapsed:?}", ids.len());
    }
}

#[test]
fn a_revolved_form_can_reach_the_plan_range_only_when_refined() {
    let mut s = Session::new();
    s.execute(
        "family",
        &json!({"name":"Sleeve","types":{"One":{}},"forms":[{
            "profile":[[19900,0],[20000,0],[20000,500],[19900,500]],"axis":[[0,0],[0,1]],"from":5.625,"to":365.625
        }]}),
    )
    .unwrap();
    let depth = s.model.shown_range(100000).depth;
    let id = s.execute("component", &json!({"family":"Sleeve","at":[0,0],"offset":depth-19950.0})).unwrap()["id"].as_u64().unwrap();
    let visible = |scale| {
        let view = View { scale, cx: 0.0, cy: 250.0, width: 800, height: 600, angle: 0.0 };
        draw(&s.model, 100000, view).owners.contains(&Some(id))
    };
    assert!(!visible(0.00001));
    assert!(visible(1.0));
}

#[test]
fn a_finer_revolution_that_recedes_below_the_view_depth_stays_hidden() {
    let mut s = Session::new();
    s.execute(
        "family",
        &json!({"name":"Sleeve","types":{"One":{}},"forms":[{
            "profile":[[19900,0],[20000,0],[20000,500],[19900,500]],"axis":[[0,0],[0,1]],"to":360
        }]}),
    )
    .unwrap();
    // The 32-sided ring has a vertex at its highest point. The fine ring misses it by more than 0.03 mm.
    let offset = s.model.shown_range(100000).depth - 19999.97;
    let id = s.execute("component", &json!({"family":"Sleeve","at":[0,0],"offset":offset})).unwrap()["id"].as_u64().unwrap();
    let shown = |scale| {
        let v = View { scale, cx: 0.0, cy: 250.0, width: 800, height: 600, angle: 0.0 };
        draw(&s.model, 100000, v).owners.contains(&Some(id))
    };
    assert!(shown(0.00001));
    assert!(!shown(1.0));
}
