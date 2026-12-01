//! A family void contributes to daylight only where it crosses the actual wall.
use super::{Id, P2, Session, Value, id_of, json, run};
use crate::model::Element;
use crate::walls;

fn wall_and_cutter(mut wall: Value, xs: [f64; 2], ys: [f64; 2], station: f64) -> (Session, Id, Id) {
    let mut s = Session::new();
    run(&mut s, "type", json!({"category":"wall", "name":"Daylight Host", "thickness":300}));
    wall["type"] = json!("Daylight Host");
    wall["location"] = json!("centre");
    wall["height"] = json!(3000);
    let host = run(&mut s, "wall", wall)["ids"][0].as_u64().unwrap();
    let [x0, x1] = xs;
    let [y0, y1] = ys;
    run(
        &mut s,
        "family",
        json!({"name":"Daylight cutter", "category":"window", "types":{"A":{}},
        "parameters":[{"name":"Width", "value":x1-x0},{"name":"Height", "value":1000}],
        "forms":[{"void":true, "cuts":"host", "profile":[[x0,y0],[x1,y0],[x1,y1],[x0,y1]],"from":0,"to":1000}]}),
    );
    let window = id_of(run(&mut s, "window", json!({"family":"Daylight cutter","wall":host,"offset":station,"sill":1400})));
    (s, host, window)
}

fn clear(s: &Session, window: Id) -> f64 {
    let e @ Element::Window(o) = &s.model.elements[&window] else { panic!("expected the shaped window") };
    crate::opening_areas::clear_area(&s.model, e, o).unwrap()
}

#[test]
fn daylight_curved_wall_uses_the_face_chord_split_by_another_windows_jamb() {
    // On this quarter-circle, the middle station is halfway along one of the wall's 25 chords.
    let station = 1000.0 * std::f64::consts::FRAC_PI_2;
    let build = |reach: f64| wall_and_cutter(json!({"points":[[0,0],[2000,2000]],"arc":90}), [-1.0, 1.0], [-reach, 170.0], station);
    let add_lower_window = |s: &mut Session, wall| {
        run(s, "type", json!({"category":"window","name":"Lower window","width":200,"height":300,"sill":100}));
        run(s, "window", json!({"wall":wall,"offset":station+100.0,"sill":100,"type":"Lower window"}));
    };

    let (mut s, wall, window) = build(149.3);
    let Element::Window(o) = &s.model.elements[&window] else { panic!("expected the shaped window") };
    let frame = s.model.opening_placement(o).unwrap();
    // Probe either side of the shared radial edge at 149.7 mm toward the convex face, beyond the cutter.
    let probes = [-0.75, 0.75].map(|x| frame.place([x, -149.7, 500.0]));
    let covered = |s: &Session| {
        let prisms = walls::prisms(&s.model, wall, true);
        probes.map(|[x, y, z]| {
            let q = P2(x, y);
            prisms.iter().any(|p| crate::geom::contains(&p.ring, q) && p.bottom.at(q) < z && z < p.top.at(q))
        })
    };
    assert_eq!(covered(&s), [false; 2], "the unsplit outer chord lies inside both probes");
    let unsplit = clear(&s, window);
    assert!(unsplit > 1500.0 && unsplit < 2500.0, "the unbroken chord admits light through the 2 mm slit: {unsplit} mm²");
    add_lower_window(&mut s, wall);
    assert_eq!(covered(&s), [true; 2], "the lower window's jamb splits the wall faces even at the upper cutter's height");
    let split = clear(&s, window);

    let (mut deep, host, positive) = build(151.0);
    add_lower_window(&mut deep, host);
    let extended = clear(&deep, positive);
    println!("upper slit in curved wall: without jamb {unsplit:.6}, with jamb {split:.6}, with jamb and deeper cutter {extended:.6} mm²");
    assert!(extended > 1500.0 && extended < 2500.0, "extending the cutter reaches the actual convex face");
    assert_eq!(split, 0.0, "solid remains across the full slit after the real face is split at the jamb");
}

#[test]
fn daylight_straight_wall_excludes_a_family_cutter_past_its_end() {
    let build = |station| wall_and_cutter(json!({"points":[[0,0],[2000,0]]}), [600.0, 700.0], [-170.0, 170.0], station);
    let (inside, _, control) = build(1000.0);
    let (beyond, host, window) = build(1500.0);
    let e = &beyond.model.elements[&window];
    let cuts = beyond.model.opening_voids(e);
    assert_eq!(cuts.len(), 1);
    assert!(cuts[0].iter().flatten().all(|p| p[0] >= 2100.0 && p[0] <= 2200.0));
    assert!(crate::view3d::own_meshes(&beyond.model, host, None).iter().all(|mesh| crate::csg::misses(mesh, &cuts[0])));
    let through = clear(&inside, control);
    let outside = clear(&beyond, window);
    println!("straight wall extent: cutter at x=1600..1700 {through:.6}, at x=2100..2200 {outside:.6} mm²");
    assert!((through - 100_000.0).abs() < 1e-5);
    assert_eq!(outside, 0.0, "the displaced cutter misses the 2000 mm wall entirely");
}
