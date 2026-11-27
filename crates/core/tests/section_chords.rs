use bimcraft_core::engine::Session;
use bimcraft_core::geom::P2;
use bimcraft_core::render::{self, View};
use serde_json::json;

#[test]
fn a_cut_outside_the_default_polygon_appears_in_the_picture_and_overlay() {
    let mut s = Session::new();
    s.execute(
        "family",
        &json!({"name":"Barrel","types":{"One":{}},
        "options":{"cut_in_views":true},"forms":[{"circle":{"centre":[0,0],"radius":20000},"to":600}]}),
    )
    .unwrap();
    let owner = s.execute("component", &json!({"family":"Barrel","at":[0,0],"angle":5.625})).unwrap()["id"].as_u64().unwrap();
    // At x = 0 the default polygon ends at y = 19903.7, before the near plane.
    let id = s.execute("section", &json!({"start":[-10000,19950],"end":[10000,19950],"depth":150})).unwrap()["id"].as_u64().unwrap();
    let view = View { cx: 10000.0, cy: 300.0, scale: 0.5, width: 800, height: 400, angle: 0.0 };
    let (image, drawing) = render::section_picture_and_over(&s.model, id, view, view, &[]);
    assert_eq!(image.unwrap().pick(400.0, 200.0), Some(owner));
    assert_eq!(drawing.pick(view.px(P2(10000.0, 600.0)), 1.0), Some(owner));
    let deferred = render::SectionWork::new_deferred(&s.model);
    let (image, drawing) = render::section_picture_and_over_with(&s.model, &deferred, id, view, view, &[]);
    assert_eq!(image.unwrap().pick(400.0, 200.0), Some(owner));
    assert_eq!(drawing.pick(view.px(P2(10000.0, 600.0)), 1.0), Some(owner));
}

#[test]
fn projected_elevation_and_section_follow_the_analytic_edge() {
    let mut s = Session::new();
    s.execute(
        "family",
        &json!({"name":"Wheel","types":{"One":{}},"forms":[{
        "circle":{"centre":[0,0],"radius":20000},"plane":"xz","from":-200,"to":200}]}),
    )
    .unwrap();
    let owner = s.execute("component", &json!({"family":"Wheel","at":[0,0]})).unwrap()["id"].as_u64().unwrap();
    let theta = std::f64::consts::PI / 32.0;
    let (x, z) = (20000.0 * theta.cos(), 20000.0 * theta.sin());
    for (command, args) in [("section", json!({"start":[-25000,-100],"end":[25000,-100]})), ("elevation", json!({"facing":"south"}))] {
        let id = s.execute(command, &args).unwrap()["id"].as_u64().unwrap();
        let line = s.model.section_geometry(id).unwrap();
        let along = (P2(x, 0.0) - line.start).dot((line.end - line.start).unit());
        let view = View { cx: along, cy: z, width: 320, height: 200, scale: 1.0, angle: 0.0 };
        let picture = render::section_picture(&s.model, id, view, &[]).unwrap();
        let right = (line.end - line.start).unit().0;
        assert_eq!(picture.pick(160.0 - right * 3.0, 100.0), Some(owner), "{command}, edge interior");
        assert_ne!(picture.pick(160.0 + right * 3.0, 100.0), Some(owner), "{command}, edge exterior");
    }
}

#[test]
fn high_density_picture_uses_the_chords_of_its_logical_cut_drawing() {
    let mut s = Session::new();
    let wheel = |profile: serde_json::Value| {
        let mut form = json!({"plane":"xz","from":-200,"to":200});
        form.as_object_mut().unwrap().extend(profile.as_object().unwrap().clone());
        json!({"types":{"One":{}},"forms":[form]})
    };
    let mut round = wheel(json!({"circle":{"centre":[0,0],"radius":20000}}));
    round["name"] = json!("Wheel");
    s.execute("family", &round).unwrap();
    let owner = s.execute("component", &json!({"family":"Wheel","at":[0,0]})).unwrap()["id"].as_u64().unwrap();
    let section = s.execute("section", &json!({"start":[-25000,-100],"end":[25000,-100]})).unwrap()["id"].as_u64().unwrap();
    let logical = View { cx: 45000.0, cy: 0.0, width: 100, height: 320, scale: 0.02, angle: 0.0 };
    let physical = View { width: 200, height: 640, scale: 0.04, ..logical };
    let mask = |s: &Session, view: View| {
        let image = render::section_picture_and_over(&s.model, section, view, physical, &[]).0.unwrap();
        (0..image.height)
            .flat_map(|y| (0..image.width).map(move |x| (x, y)))
            .map(|(x, y)| image.pick(f64::from(x), f64::from(y)) == Some(owner))
            .collect::<Vec<_>>()
    };
    let retina = mask(&s, logical);
    let physical_mesh = mask(&s, physical);
    // The 0.02 px/mm logical drawing rounds its half-pixel tolerance down to 16 mm.
    // Make its triangle-boundary oracle directly from that regular polygon in the same plane.
    let sides = (std::f64::consts::PI / (1.0f64 - 16.0 / 20000.0).acos()).ceil() as u32;
    let ring: Vec<_> = (0..sides)
        .map(|i| {
            let a = std::f64::consts::TAU * f64::from(i) / f64::from(sides);
            [20000.0 * a.cos(), 20000.0 * a.sin()]
        })
        .collect();
    let polygon = serde_json::from_value(wheel(json!({"profile":ring}))).unwrap();
    s.model_mut().families.insert("Wheel".into(), polygon);
    let expected = mask(&s, logical);
    assert!(retina == expected, "the raster and the logical drawing picked different polygons");
    assert!(retina != physical_mesh, "the fixture must distinguish both resolutions");
}

#[test]
#[ignore = "measures repeated section draws; run on a quiet machine with --nocapture"]
fn time_a_section_of_curved_copies() {
    use bimcraft_core::render::SectionWork;
    let mut s = Session::new();
    s.execute(
        "family",
        &json!({"name":"Wheel","types":{"One":{}},"parameters":[{"name":"R","value":2000,"instance":true}],
        "forms":[{"circle":{"centre":[0,0],"radius":"R"},"plane":"xz","from":-200,"to":200}]}),
    )
    .unwrap();
    for x in 0..20 {
        for y in 0..4 {
            s.execute("component", &json!({"family":"Wheel","at":[x*6000,y*6000],"params":{"R":2000+4*x+y}})).unwrap();
        }
    }
    let section = s.execute("section", &json!({"start":[-4000,0],"end":[120000,0],"depth":6500})).unwrap()["id"].as_u64().unwrap();
    let w = SectionWork::new_deferred(&s.model);
    let view = View { cx: 4000.0, cy: 0.0, scale: 0.2, width: 480, height: 300, angle: 0.0 };
    for shift in [0.0, 0.0, 2000.0, 2000.0, 0.0, 0.0] {
        let t = std::time::Instant::now();
        let v = View { cx: view.cx + shift, ..view };
        let (image, drawing) = render::section_picture_and_over_with(&s.model, &w, section, v, v, &[]);
        let dt = t.elapsed();
        let img = image.unwrap();
        let painted = (0..img.height)
            .flat_map(|y| (0..img.width).map(move |x| (x, y)))
            .filter(|&(x, y)| img.pick(f64::from(x), f64::from(y)).is_some())
            .count();
        println!("80 parameterized wheels; shift {shift}, hits {painted}, cut primitives {}: {dt:?}", drawing.prims.len());
    }
}
