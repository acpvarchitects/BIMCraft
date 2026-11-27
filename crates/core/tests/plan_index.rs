use bimcraft_core::{
    engine::Session,
    geom::P2,
    model::Element,
    render::{self, Prim, View},
};
use serde_json::json;

fn view(x: f64) -> View {
    View { cx: x, cy: 0.0, width: 500, height: 500, scale: 0.5, angle: 0.0 }
}

#[test]
fn a_line_draws_and_picks_in_its_own_window_without_building_its_far_form() {
    let mut s = Session::new();
    s.execute(
        "family",
        &json!({"name":"Marker","types":{"A":{}},"forms":[{
        "circle":{"centre":[50000,0],"radius":1000},"to":500}],
        "model_lines":[{"start":[-400,0,0],"end":[400,0,0]}]}),
    )
    .unwrap();
    let id = s.execute("component", &json!({"family":"Marker","at":[0,0]})).unwrap()["id"].as_u64().unwrap();
    for x in [0.0, 50000.0] {
        let v = view(x);
        let d = render::draw(&s.model, 100000, v);
        let mut count = 0;
        for (p, owner) in d.prims.iter().zip(&d.owners) {
            if *owner != Some(id) {
                continue;
            }
            if let Prim::Line { pts, .. } = p {
                for &q in pts {
                    assert!((v.mm(q).0 - x).abs() < 2000.0, "the other geometry was emitted at {x}");
                }
                count += 1;
            }
        }
        assert!(count > 0);
        if x == 0.0 {
            assert_eq!(d.pick(v.px(P2(0.0, 0.0)), 1.0), Some(id));
        }
    }
}

#[test]
#[ignore = "compare the same 10,000 placements on the base and indexed branches"]
fn time_plan_index_redraw_pan_and_edit() {
    let mut s = Session::new();
    s.execute(
        "family",
        &json!({"name":"Panel","types":{"A":{}},"parameters":[{"name":"Height","instance":true,"value":600}],
        "forms":[{"profile":[[0,0],[800,0],[800,500],[0,500]],"to":"Height"}]}),
    )
    .unwrap();
    let first = s.execute("component", &json!({"family":"Panel","at":[0,0]})).unwrap()["id"].as_u64().unwrap();
    let m = s.model_mut();
    let Element::Component(prototype) = m.elements.get(first).unwrap().clone() else { panic!("panel") };
    let mut target = first;
    for i in 1..10000 {
        let mut c = prototype.clone();
        c.at = P2(f64::from(i % 100) * 2000.0, f64::from(i / 100) * 2000.0);
        c.params.insert("Height".into(), json!(600 + i));
        let id = m.insert(Element::Component(c));
        if i == 101 {
            target = id;
        }
    }
    s.model.lookup();
    let v = View { cx: 2000.0, cy: 2000.0, width: 800, height: 600, scale: 0.1, angle: 0.0 };
    for (name, x) in [("cold", 2000.0), ("redraw", 2000.0), ("pan", 6000.0), ("edit", 6000.0), ("redraw edit", 6000.0)] {
        if name == "edit" {
            s.execute("modify", &json!({"id":target,"params":{"Height":500}})).unwrap();
        }
        let t = std::time::Instant::now();
        let d = std::hint::black_box(render::draw(&s.model, 100000, View { cx: x, ..v }));
        let dt = t.elapsed();
        let owners = std::collections::BTreeSet::from_iter(d.owners.iter().flatten());
        println!("{name}: {} owners, {} primitives, {dt:?}", owners.len(), d.prims.len());
    }
}

#[test]
fn a_level_symbol_and_its_nested_mark_remain_pickable_away_from_a_small_host_form() {
    let mut s = Session::new();
    s.execute(
        "family",
        &json!({"name":"Marker","types":{"A":{}},"forms":[{"profile":[[0,0],[100,0],[100,100],[0,100]],"to":500}],
        "symbols":[{"line":[[29600,0],[30400,0]]}],
        "nested":[{"name":"Arrow","family":{"types":{"A":{}},"symbols":[{"line":[[-300,0],[300,0]]}]}}],
        "nested_instances":[{"family":"Arrow","type":"A","at":[50000,0]}]}),
    )
    .unwrap();
    let id = s.execute("component", &json!({"family":"Marker","at":[0,0]})).unwrap()["id"].as_u64().unwrap();
    for x in [30000.0, 50000.0] {
        let v = view(x);
        let d = render::draw(&s.model, 100000, v);
        assert_eq!(d.pick(v.px(P2(x, 0.0)), 1.0), Some(id));
    }
}
