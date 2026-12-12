//! Where a view's colour fill legends stand in a drawing of it (`render::legend_boxes`, `render::legend_at`), and where a
//! legend let go with its box's top left at a point of the drawing stands (`render::legend_corner`): what a front end drags
//! a legend by, in a plan, a section or an elevation, and a 3D view.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::geom::P2;
use crate::model::Id;
use crate::render::{self, Drawing, LegendBox, Prim};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn first(v: &Value) -> Id {
    v["ids"].get(0).or(Some(&v["id"])).and_then(Value::as_u64).unwrap()
}

/// A wall with a metre square of crust on its exterior and an elevation that sees it, a floor with one on its top, and each
/// view (the elevation, the plan of Level 1 and the 3D view) coloured by condition with its legend placed: the views.
fn coloured() -> (Session, [Id; 3]) {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[1000, 500], [2000, 500], [2000, 1500], [1000, 1500]], "condition": "crust"}),
    );
    let f = first(&run(&mut s, "floor", json!({"boundary": [[0, 500], [6000, 500], [6000, 5000], [0, 5000]]})));
    run(
        &mut s,
        "survey_area",
        json!({"host": f, "face": "top", "outline": [[500, 1000], [1500, 1000], [1500, 2000], [500, 2000]], "condition": "crust"}),
    );
    let e = first(&run(&mut s, "elevation", json!({"on": w, "at": [3000, -3000]})));
    run(&mut s, "colour_fill", json!({"view": e, "by": "Condition", "legend": [0, 2800]}));
    run(&mut s, "colour_fill", json!({"view": 100000, "by": "Condition", "legend": [-2000, 6000]}));
    let three = run(&mut s, "colour_fill", json!({"view": "{3D}", "by": "Condition", "legend": [10, 10]}))["view"].as_u64().unwrap();
    (s, [e, 100000, three])
}

/// Drawing `view`, at `at` where it is a section's or a plan's (the 3D view's legends are drawn over a picture 1200 by 800).
fn drawn(s: &Session, view: Id, at: Option<render::View>) -> Drawing {
    let m = &s.model;
    if m.plan_level(view).is_some() {
        render::draw(m, view, at.unwrap_or_else(|| render::plan_fit(m, view, 1200, 800, false)))
    } else if m.section_geometry(view).is_some() {
        render::section(m, view, at.unwrap_or_else(|| render::section_fit(m, view, 1200, 800)))
    } else {
        render::legends_3d(m, view, 1200, 800).expect("the 3D view draws its legend")
    }
}

/// The frame of each legend `d` draws: the closed line round the paper no element owns.
fn frames(d: &Drawing) -> Vec<Vec<(f32, f32)>> {
    let papers: Vec<_> = d
        .prims
        .iter()
        .zip(&d.owners)
        .filter_map(|(p, o)| match p {
            Prim::Fill { rings, color } if o.is_none() && *color == render::PAPER => Some(rings[0].clone()),
            _ => None,
        })
        .collect();
    d.prims
        .iter()
        .filter_map(|p| match p {
            Prim::Line { pts, closed: true, .. } if papers.contains(pts) => Some(pts.clone()),
            _ => None,
        })
        .collect()
}

fn near((a, b): (f32, f32), (c, e): (f32, f32)) -> bool {
    (a - c).abs() < 0.5 && (b - e).abs() < 0.5
}

#[test]
fn a_legends_box_is_where_each_kind_of_view_draws_it() {
    let (s, views) = coloured();
    for view in views {
        let d = drawn(&s, view, None);
        let boxes = render::legend_boxes(&s.model, view, &d);
        assert_eq!(boxes.len(), 1, "{view}: {boxes:?}");
        let LegendBox { category, lo, hi } = boxes[0].clone();
        assert_eq!(category, "surveyarea");
        let frame = frames(&d);
        assert_eq!(frame.len(), 1, "{view}: one legend drawn");
        assert!(near(frame[0][0], lo) && near(frame[0][2], hi), "{view}: drawn at {:?}, boxed at {lo:?} to {hi:?}", frame[0]);
        // What is under a point of the box is the legend; past it, nothing.
        let mid = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
        assert_eq!(render::legend_at(&s.model, view, &d, mid).map(|b| b.category), Some("surveyarea".to_string()));
        assert_eq!(render::legend_at(&s.model, view, &d, (hi.0 + 2.0, mid.1)), None);
    }
}

#[test]
fn a_legend_let_go_at_a_point_stands_there_in_the_drawing_its_svg_and_a_file() {
    let (mut s, views) = coloured();
    for view in views {
        let d = drawn(&s, view, None);
        let lo = render::legend_boxes(&s.model, view, &d)[0].lo;
        let to = (lo.0 + 40.0, lo.1 + 25.0);
        let P2(x, y) = render::legend_corner(&s.model, view, &d, to);
        run(&mut s, "colour_fill", json!({"view": view, "legend": [x, y]}));
        // Drawn again as it was framed, the legend stands where it was let go: the screen, the SVG and the PDF draw it so.
        let again = drawn(&s, view, Some(d.view));
        let moved = render::legend_boxes(&s.model, view, &again)[0].lo;
        assert!(near(moved, to), "{view}: let go at {to:?}, drawn at {moved:?}");
        let frame = frames(&again).remove(0);
        assert!(near(frame[0], to));
        assert!(render::svg(&again).contains(&render::path_data(&frame, true)), "{view}: its SVG draws the frame there");
    }
    let text = s.model.to_json().unwrap();
    let (back, left_out) = crate::model::Model::read(&text).unwrap();
    assert!(left_out.is_empty());
    assert_eq!(back, *s.model);
}
