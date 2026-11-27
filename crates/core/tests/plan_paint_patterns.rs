use bimcraft_core::engine::Session;
use bimcraft_core::geom::P2;
use bimcraft_core::render::{self, Part, Prim, View};
use serde_json::{Value, json};

const FORM: &str = "c21bb82e-ef20-40fb-a093-cce66e4d3458";

#[allow(clippy::panic)] // Include the failing fixture command and arguments in the test output.
fn run(s: &mut Session, cmd: &str, args: Value) -> Value {
    s.execute(cmd, &args).unwrap_or_else(|error| panic!("{cmd} {args}: {error}"))
}
fn setup(forms: Vec<Value>) -> Session {
    let mut s = Session::new();
    run(&mut s, "fill_pattern", json!({"name":"Courses","target":"model","lines":[{"angle":0,"spacing":100}]}));
    run(&mut s, "material", json!({"name":"Tile","color":[120,100,80],"surface":"Courses"}));
    run(&mut s, "family", json!({"name":"Panel","types":{"A":{}},"forms":forms}));
    s
}
#[allow(clippy::unwrap_used)] // A successful fixture placement must return its element ID.
fn place(s: &mut Session, x: f64, angle: f64) -> u64 {
    run(s, "component", json!({"family":"Panel","at":[x,0],"angle":angle}))["id"].as_u64().unwrap()
}
fn paint(s: &mut Session, owner: u64, face: Value) {
    run(s, "paint", json!({"id":owner,"form":FORM,"face":face,"material":"Tile"}));
}
fn courses(s: &Session, owner: u64, v: View) -> Vec<[P2; 2]> {
    let drawing = render::draw(&s.model, 100000, v);
    drawing
        .prims
        .iter()
        .zip(&drawing.owners)
        .zip(&drawing.parts)
        .filter_map(|((primitive, id), part)| match primitive {
            Prim::Line { pts, .. } if *part == Part::Pattern && *id == Some(owner) && pts.len() == 2 => Some([v.mm(pts[0]), v.mm(pts[1])]),
            _ => None,
        })
        .collect()
}
fn rect(a: f64, b: f64, c: f64, d: f64) -> Vec<Value> {
    let corners = [[a, b], [c, b], [c, d], [a, d]];
    (0..4).map(|i| json!({"start":corners[i],"end":corners[(i+1)%4]})).collect()
}

#[test]
fn a_hole_in_an_upper_piece_reveals_the_lower_courses_and_an_island_masks_them() {
    let top = json!({"guid":FORM,"profile":[[0,0],[1000,0],[1000,600],[0,600]],"to":200});
    let mut loops = rect(100.0, 80.0, 900.0, 520.0);
    loops.extend(rect(220.0, 100.0, 780.0, 500.0));
    loops.extend(rect(430.0, 150.0, 570.0, 450.0));
    let mut s = setup(vec![top, json!({"sketch":loops,"from":210,"to":450})]);
    let id = place(&mut s, 0.0, 0.0);
    let v = View { cx: 500.0, cy: 300.0, scale: 0.5, width: 800, height: 600, angle: 0.0 };
    run(&mut s, "detail", json!({"view":100000,"detail":"fine"}));
    assert!(courses(&s, id, v).is_empty());
    paint(&mut s, id, json!("end"));
    let lines = courses(&s, id, v);
    let contains = |x: f64| lines.iter().any(|[a, b]| (a.1 - 300.0).abs() < 0.1 && a.0.min(b.0) < x && a.0.max(b.0) > x);
    for x in [47.5, 307.5, 697.5, 957.5] {
        assert!(contains(x), "missing surface at {x}");
    }
    for x in [167.5, 512.5, 847.5] {
        assert!(!contains(x), "surface behind another form at {x}");
    }
    run(&mut s, "detail", json!({"view":100000,"detail":"medium"}));
    assert!(courses(&s, id, v).is_empty());
}

#[test]
fn different_paint_on_two_copies_and_a_zoomed_chord_use_the_displayed_caps() {
    let mut s = setup(vec![
        json!({"guid":FORM,"circle":{"centre":[0,0],"radius":20000},"to":350}),
        json!({"profile":[[-400,-400],[400,-400],[400,400],[-400,400]],"to":900,"visibility":{"fine":false}}),
    ]);
    let first = place(&mut s, 0.0, 0.0);
    let second = place(&mut s, 60000.0, 0.0);
    run(&mut s, "detail", json!({"view":100000,"detail":"fine"}));
    paint(&mut s, first, json!("end"));
    // At y=2000 the ordinary 32-gon's edge is over 90 mm inside the circle.
    let x = (20000f64.powi(2) - 2000f64.powi(2)).sqrt();
    let edge = View { cx: x, cy: 2000.0, width: 400, height: 250, scale: 2.0, angle: 0.0 };
    let lines = courses(&s, first, edge);
    let farthest = lines.iter().filter(|[a, _]| (a.1 - 2000.0).abs() < 0.2).map(|[a, b]| a.0.max(b.0)).fold(f64::NEG_INFINITY, f64::max);
    assert!((farthest - x).abs() < 1.0, "cap courses end at {farthest}; analytic edge at {x}");
    assert!(courses(&s, second, View { cx: x + 60000.0, ..edge }).is_empty());
    paint(&mut s, second, json!("start"));
    assert!(courses(&s, second, View { cx: x + 60000.0, ..edge }).is_empty());
}

#[test]
fn a_hidden_piece_leaves_the_tiling_anchored_in_the_turned_family() {
    let lower = json!({"guid":FORM,"profile":[[0,0],[1000,0],[1000,500],[0,500]],"to":200});
    let upper = json!({"profile":[[0,0],[1000,0],[1000,500],[0,500]],"from":220,"to":500,"visibility":{"fine":false}});
    let mut s = setup(vec![lower, upper]);
    let id = place(&mut s, 2100.0, 30.0);
    paint(&mut s, id, json!("end"));
    run(&mut s, "detail", json!({"view":100000,"detail":"fine"}));
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let v = View { cx: 2400.0, cy: 350.0, scale: 0.5, width: 900, height: 800, angle: 13.0 };
    let lines = courses(&s, id, v);
    assert!(lines.len() >= 4);
    for [a, b] in lines {
        let perpendicular = |p: P2| -(p.0 - 2100.0) * sin + p.1 * cos;
        assert!((perpendicular(a) - perpendicular(b)).abs() < 0.1);
        assert!((perpendicular(a) / 100.0 - (perpendicular(a) / 100.0).round()).abs() < 0.01);
    }
}

#[test]
#[ignore = "compare a project's unpainted and painted redraws at the same camera"]
fn time_plan_paint_for_repeated_facade_panels() {
    use bimcraft_core::model::Element;
    use std::time::Instant;
    let mut s = setup(vec![json!({"guid":FORM,"profile":[[0,0],[1000,0],[1000,600],[0,600]],"to":200})]);
    let id = place(&mut s, 0.0, 0.0);
    let mut clean = Session::new();
    clean.model = s.model.clone();
    paint(&mut s, id, json!("end"));
    let camera = View { cx: 6000.0, cy: 3000.0, width: 800, height: 500, scale: 0.05, angle: 0.0 };
    for (name, session) in [("plain", &mut clean), ("painted", &mut s)] {
        let m = session.model_mut();
        let Some(Element::Component(first)) = m.elements.get(id).cloned() else { panic!("panel") };
        for x in 0..20 {
            for y in 0..12 {
                if x == 0 && y == 0 {
                    continue;
                }
                let mut c = first.clone();
                c.at = P2(f64::from(x * 1150), f64::from(y * 750));
                m.insert(Element::Component(c));
            }
        }
        run(session, "detail", json!({"view":100000,"detail":"fine"}));
        for x in [6000.0, 6000.0, 9000.0, 9000.0] {
            let start = Instant::now();
            let draw = std::hint::black_box(render::draw(&session.model, 100000, View { cx: x, ..camera }));
            let elapsed = start.elapsed();
            let strokes = draw.parts.iter().filter(|p| **p == Part::Pattern).count();
            println!("{name}, 240 panels, camera x={x}, {strokes} pattern primitives, {elapsed:?}");
        }
    }
}

#[test]
fn partially_coincident_tops_show_only_the_frontmost_finish_in_their_overlap() {
    const OTHER: &str = "c21bb82e-ef20-40fb-a093-cce66e4d3409";
    let a = json!({"guid":FORM,"profile":[[0,0],[650,0],[650,600],[0,600]],"to":200});
    let b = json!({"guid":OTHER,"profile":[[300,0],[950,0],[950,600],[300,600]],"to":200});
    let v = View { cx: 475.0, cy: 300.0, scale: 0.5, width: 700, height: 500, angle: 0.0 };
    for reverse in [false, true] {
        let forms = if reverse { vec![b.clone(), a.clone()] } else { vec![a.clone(), b.clone()] };
        let mut s = setup(forms);
        run(&mut s, "fill_pattern", json!({"name":"Vertical","target":"model","lines":[{"angle":90,"spacing":100}]}));
        run(&mut s, "material", json!({"name":"Slats","color":[80,100,150],"surface":"Vertical"}));
        let id = place(&mut s, 0.0, 0.0);
        paint(&mut s, id, json!("end"));
        run(&mut s, "paint", json!({"id":id,"form":OTHER,"face":"end","material":"Slats"}));
        run(&mut s, "detail", json!({"view":100000,"detail":"fine"}));
        let lines = courses(&s, id, v);
        let across = |x: f64, y: f64| {
            lines.iter().any(|[a, b]| (a.1 - y).abs() < 0.1 && (b.1 - y).abs() < 0.1 && a.0.min(b.0) < x && x < a.0.max(b.0))
        };
        let along = |x: f64, y: f64| {
            lines.iter().any(|[a, b]| (a.0 - x).abs() < 0.1 && (b.0 - x).abs() < 0.1 && a.1.min(b.1) < y && y < a.1.max(b.1))
        };
        assert!(across(151.0, 300.0));
        assert!(along(800.0, 307.0));
        assert_eq!(across(461.0, 300.0), !reverse);
        assert_eq!(along(500.0, 307.0), reverse);
    }
}
