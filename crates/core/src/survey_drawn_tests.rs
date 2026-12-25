//! Survey areas drawn (`render/survey.rs`, the 3D scene) and coloured by a view's colour fill (`graphics/colour_fill.rs`,
//! `commands/colour_fill.rs`): on their host's face in sections, elevations and the 3D view, hidden with their host or their
//! category, filled in the colour of what they hold, with a legend; in SVG as any fill; in a file, with the view.

use serde_json::{Value, json};

use crate::decay::Decay;
use crate::engine::Session;
use crate::graphics::Look;
use crate::graphics::colour_fill::NOT_SET;
use crate::model::Id;
use crate::render::{self, Prim, Rgb};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn first(v: &Value) -> Id {
    v["ids"].get(0).or(Some(&v["id"])).and_then(Value::as_u64).unwrap()
}

fn area(s: &Session, id: Id) -> &crate::survey_area::SurveyArea {
    match s.model.elements.get(id) {
        Some(crate::model::Element::SurveyArea(a)) => a,
        other => panic!("{id} is no survey area: {other:?}"),
    }
}

fn rgb([r, g, b]: [u8; 3]) -> Rgb {
    Rgb(r, g, b)
}

/// A wall 6 m long and 3 m tall with two areas on its exterior: a metre square of crust from 1 m along and 0.5 m up, and
/// one of nothing said from 4 m along; and an elevation looking at that face.
fn surveyed() -> (Session, Id, Id, Id, Id) {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    let crust = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[1000, 500], [2000, 500], [2000, 1500], [1000, 1500]], "condition": "crust"}),
    ));
    let plain = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[4000, 500], [5000, 500], [5000, 1500], [4000, 1500]]}),
    ));
    let e = first(&run(&mut s, "elevation", json!({"on": w, "at": [3000, 3000]})));
    (s, w, crust, plain, e)
}

/// The fills element `id` owns in section or elevation `view`'s drawing, and their colours.
fn fills_of(s: &Session, view: Id, id: Option<Id>) -> Vec<Rgb> {
    let d = render::section(&s.model, view, render::section_fit(&s.model, view, 1200, 800));
    d.prims
        .iter()
        .zip(&d.owners)
        .filter(|(_, o)| **o == id)
        .flat_map(|(p, _)| p.paint())
        .filter_map(|p| match p {
            Prim::Fill { color, .. } => Some(*color),
            _ => None,
        })
        .collect()
}

#[test]
fn a_survey_area_is_drawn_in_an_elevation_that_sees_its_face_and_hidden_with_its_host() {
    let (mut s, w, crust, _, e) = surveyed();
    assert_eq!(fills_of(&s, e, Some(crust)), vec![rgb(NOT_SET)], "drawn in the grey of no value until coloured");
    // Its place in the elevation: along the wall, and up.
    let d = render::section(&s.model, e, render::section_fit(&s.model, e, 1200, 800));
    let v = s.model.section_geometry(e).unwrap();
    let rings = s.model.survey_in_section(area(&s, crust), &v);
    let (lo, hi) = rings[0].iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| (lo.min(q.1), hi.max(q.1)));
    assert!((lo - 500.0).abs() < 1e-6 && (hi - 1500.0).abs() < 1e-6, "{rings:?}");
    assert!(d.owners.contains(&Some(crust)));
    // Hidden with its host, with its own category, and in a view looking at the wall's other face.
    run(&mut s, "graphics", json!({"view": e, "hide": ["wall"]}));
    assert!(fills_of(&s, e, Some(crust)).is_empty(), "its host hidden, it is too");
    run(&mut s, "graphics", json!({"view": e, "show": ["wall"], "hide": ["surveyarea"]}));
    assert!(fills_of(&s, e, Some(crust)).is_empty(), "survey areas hidden");
    run(&mut s, "graphics", json!({"view": e, "show": ["surveyarea"], "hide_elements": [w]}));
    assert!(fills_of(&s, e, Some(crust)).is_empty(), "its host hidden by element");
    let back = first(&run(&mut s, "elevation", json!({"on": w, "at": [3000, -3000]})));
    assert!(fills_of(&s, back, Some(crust)).is_empty(), "a view of the interior doesn't see it");
}

#[test]
fn a_colour_fill_colours_survey_areas_by_condition_with_a_legend() {
    let (mut s, _, crust, plain, e) = surveyed();
    let r = run(&mut s, "colour_fill", json!({"view": e, "by": "condition", "legend": [0, 2800]}));
    assert_eq!(r["colour_fill"]["by"], "Condition", "{r}");
    assert_eq!(r["category"], "surveyarea");
    let crust_colour = Decay::Crust.colour().unwrap();
    assert_eq!(fills_of(&s, e, Some(crust)), vec![rgb(crust_colour)]);
    assert_eq!(fills_of(&s, e, Some(plain)), vec![rgb(NOT_SET)], "no value: the neutral grey");
    // The legend: Crust, then None, with counts and net areas.
    let rows = r["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{r}");
    assert_eq!((rows[0]["value"].clone(), rows[0]["count"].clone(), rows[0]["area_m2"].clone()), (json!("Crust"), json!(1), json!(1.0)));
    assert_eq!((rows[1]["value"].clone(), rows[1]["label"].clone()), (Value::Null, json!("None")));
    // Drawn in the view as swatches no element owns.
    let unowned = fills_of(&s, e, None);
    assert!(unowned.contains(&rgb(crust_colour)) && unowned.contains(&rgb(NOT_SET)), "{unowned:?}");
    // A colour chosen, and one for what holds no value.
    run(&mut s, "colour_fill", json!({"view": e, "colors": {"Crust": "#102030", "": [1, 2, 3]}}));
    assert_eq!(fills_of(&s, e, Some(crust)), vec![Rgb(16, 32, 48)]);
    assert_eq!(fills_of(&s, e, Some(plain)), vec![Rgb(1, 2, 3)]);
    // The same in SVG, as any fill.
    let d = render::section(&s.model, e, render::section_fit(&s.model, e, 1200, 800));
    assert!(render::svg(&d).contains("#102030"), "the SVG fills it");
    // A view filter or an element's own override goes over it.
    run(&mut s, "graphics", json!({"view": e, "elements": {crust.to_string(): {"projection": {"fill": [9, 9, 9]}}}}));
    assert_eq!(fills_of(&s, e, Some(crust)), vec![Rgb(9, 9, 9)]);
    // Off, and undone.
    run(&mut s, "colour_fill", json!({"view": e, "off": true}));
    assert!(fills_of(&s, e, None).iter().all(|c| *c != Rgb(1, 2, 3)), "no legend once off");
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(run(&mut s, "colour_fill", json!({"view": e}))["colour_fill"]["by"], "Condition");
}

#[test]
fn a_survey_area_lies_on_its_face_in_3d_in_its_colour() {
    let (mut s, _, crust, _, _) = surveyed();
    let decal = |s: &Session| s.model.survey_decal(area(s, crust));
    let tris = decal(&s);
    let area: f64 = tris
        .iter()
        .map(|[p, q, r]| {
            let (a, b) = ([q[0] - p[0], q[1] - p[1], q[2] - p[2]], [r[0] - p[0], r[1] - p[1], r[2] - p[2]]);
            let c = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() / 2.0
        })
        .sum();
    assert!((area - 1e6).abs() < 1.0, "{area}");
    // A hair off the exterior face (at y = 100), so the face never shows through it.
    assert!(tris.iter().flatten().all(|p| (p[1] - (100.0 + crate::survey_area::LIFT)).abs() < 1e-6), "{tris:?}");
    // In the scene, coloured by the 3D view's colour fill.
    run(&mut s, "colour_fill", json!({"view": "{3D}", "by": "Condition"}));
    let look = Look::of_3d(&s.model);
    let scene = crate::view3d::Scene::new(&s.model);
    let colours: Vec<Rgb> = scene.facets(&look).filter(|f| f.owner == crust).map(|f| f.color).collect();
    assert!(!colours.is_empty() && colours.iter().all(|c| *c == rgb(Decay::Crust.colour().unwrap())), "{colours:?}");
    // A window cut under it takes its share out of what is drawn.
    run(&mut s, "window", json!({"at": [1500, 0]}));
    let left: f64 = decal(&s).len() as f64;
    assert!(left > tris.len() as f64, "cut round the window");
}

#[test]
fn smooth_wall_survey_decal_follows_the_bulge_and_keeps_its_hole() {
    use crate::view3d::{cross, dot, sub};

    let mut s = Session::new();
    let wall = first(&run(&mut s, "wall", json!({"points":[[0,0],[4000,0]],"height":3000})));
    run(&mut s, "add_wall_face_point", json!({"id":wall,"face":"exterior","at":[2000,1500],"z":300}));
    run(&mut s, "type", json!({"category":"window","name":"Survey window","width":900,"height":1200,"sill":900}));
    run(&mut s, "window", json!({"wall":wall,"offset":2800,"type":"Survey window"}));
    let survey = first(&run(
        &mut s,
        "survey_area",
        json!({"host":wall,"face":"exterior","outline":[[0,0],[4000,0],[4000,3000],[0,3000]],
               "holes":[[[500,500],[500,1000],[1000,1000],[1000,500]]]}),
    ));
    for smooth in [false, true] {
        if smooth {
            run(&mut s, "edit_wall_face_shape", json!({"id":wall,"face":"exterior","smooth":true}));
        }
        let a = area(&s, survey);
        let chart = s.model.face_chart(a.host, a.face).unwrap();
        let mut projected_area = 0.0;
        let mut drawn_area = 0.0;
        for tri in s.model.survey_decal(a) {
            let mid = std::array::from_fn(|i| (tri[0][i] + tri[1][i] + tri[2][i]) / 3.0);
            let uv = chart.uv(mid);
            let on = chart.point(uv);
            let n = chart.normal(uv);
            let gap = (0..3).map(|i| (mid[i] - on[i]) * n[i]).sum::<f64>();
            assert!(gap > 0.0 && gap <= crate::survey_area::LIFT + 1e-6, "smooth={smooth} at {uv:?}: {gap}");
            assert!(!(uv.0 > 500.0 && uv.0 < 1000.0 && uv.1 > 500.0 && uv.1 < 1000.0));
            let normal = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
            assert!(dot(normal, n) > 0.0);
            drawn_area += dot(normal, normal).sqrt() * 0.5;
            projected_area += crate::geom::area(&tri.map(|p| chart.uv(p))).abs();
        }
        let expected = 4000.0 * 3000.0 - 500.0 * 500.0 - 900.0 * 1200.0;
        assert!((projected_area - expected).abs() < 0.01, "{projected_area}");
        let measured = chart.measure(&a.outline, &a.holes);
        assert!((drawn_area - (measured.area - measured.cut)).abs() < 0.01, "{drawn_area} vs {measured:?}");
    }
}

#[test]
fn a_curved_walls_area_follows_its_face_in_3d() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "arc": 120, "height": 3000})));
    let a = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[500, 500], [4500, 500], [4500, 1500], [500, 1500]]}),
    ));
    let chart = {
        let area = area(&s, a);
        s.model.face_chart(area.host, area.face).unwrap()
    };
    let tris = s.model.survey_decal(area(&s, a));
    // Every corner a hair off the curved face, never cutting through it.
    for p in tris.iter().flatten() {
        let q = chart.point(chart.uv(*p));
        let d = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
        assert!((d - crate::survey_area::LIFT).abs() < 1e-6, "{d}");
    }
    // And every triangle's middle is not far inside the face either: strips narrow enough to follow the curve.
    for [p, q, r] in &tris {
        let mid = [(p[0] + q[0] + r[0]) / 3.0, (p[1] + q[1] + r[1]) / 3.0, (p[2] + q[2] + r[2]) / 3.0];
        let on = chart.point(chart.uv(mid));
        let n = chart.normal(chart.uv(mid));
        let off = (mid[0] - on[0]) * n[0] + (mid[1] - on[1]) * n[1] + (mid[2] - on[2]) * n[2];
        assert!(off > 0.0, "a triangle cuts into the face: {off}");
    }
}

#[test]
fn a_colour_fill_rides_with_its_view_in_a_file_and_is_refused_what_makes_no_sense() {
    let (mut s, _, _, _, e) = surveyed();
    run(&mut s, "colour_fill", json!({"view": e, "by": "Severity", "legend": [100, 200]}));
    let text = s.model.to_json().unwrap();
    let (back, left_out) = crate::model::Model::read(&text).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(
        crate::graphics::graphics_of(&back, e).unwrap().colour_fills,
        crate::graphics::graphics_of(&s.model, e).unwrap().colour_fills
    );
    for bad in [
        json!({"view": e, "by": "Nothing it has"}),
        json!({"view": e, "category": "dimension", "by": "Type"}),
        json!({"view": e, "legend": "here"}),
        json!({"view": e, "colors": {"Crust": "red"}}),
        json!({"view": e, "category": "wall", "legend": [0, 0]}),
    ] {
        assert!(s.execute("colour_fill", &bad).is_err(), "{bad}");
    }
}

#[test]
fn a_colour_fill_colours_another_categorys_surfaces_too() {
    let (mut s, w, _, _, _) = surveyed();
    run(&mut s, "colour_fill", json!({"view": "{3D}", "category": "walls", "by": "Type"}));
    let look = Look::of_3d(&s.model);
    let base = Rgb(1, 1, 1);
    assert_ne!(look.surface(w, base), base, "the wall takes its type's colour");
}

#[test]
fn fitting_a_view_takes_in_its_legend() {
    let (mut s, _, _, _, e) = surveyed();
    run(&mut s, "colour_fill", json!({"view": e, "by": "Condition", "legend": true}));
    // The elevation's legend frame, the paper fill no element owns, wholly in the picture fitted to it.
    let (w, h) = (1200, 800);
    let d = render::section(&s.model, e, render::section_fit(&s.model, e, w, h));
    let frame = d.prims.iter().zip(&d.owners).find_map(|(p, o)| match p {
        Prim::Fill { rings, color } if o.is_none() && *color == render::PAPER => Some(rings[0].clone()),
        _ => None,
    });
    let frame = frame.expect("the legend is drawn");
    assert!(frame.iter().all(|&(x, y)| x >= 0.0 && y >= 0.0 && x <= w as f32 && y <= h as f32), "{frame:?}");
    // A 3D view fits the model clear of its legend in the picture's corner.
    run(&mut s, "colour_fill", json!({"view": "{3D}", "by": "Condition", "legend": [5, 5]}));
    let look = Look::of_3d(&s.model);
    let (iw, ih) = look.legend_room();
    assert!(iw > 0.0 && ih > 0.0);
    let scene = crate::view3d::Scene::new(&s.model);
    let cam = scene.fit_in(crate::view3d::AZIMUTH, crate::view3d::ELEVATION, 800, 600, &look);
    for f in scene.facets(&look) {
        for p in f.corners {
            let (x, y, _) = cam.project(p);
            assert!(x >= iw || y >= ih, "{p:?} at ({x}, {y}) is under the legend ({iw}, {ih})");
        }
    }
}

fn plan_survey(s: &mut Session, host: Id, points: [[i32; 2]; 4]) -> Id {
    first(&run(s, "survey_area", json!({"host":host,"face":"top","outline":points,"condition":"crust"})))
}

fn plan_survey_fills(d: &render::Drawing, id: Id, point: crate::geom::P2) -> bool {
    let (x, y) = d.view.px(point);
    let point = crate::geom::P2(f64::from(x), f64::from(y));
    d.prims.iter().zip(&d.owners).any(|(prim, owner)| {
        *owner == Some(id)
            && prim.paint().iter().any(|prim| match prim {
                Prim::Fill { rings, .. } => rings.iter().fold(false, |inside, ring| {
                    let ring: Vec<_> = ring.iter().map(|&(x, y)| crate::geom::P2(f64::from(x), f64::from(y))).collect();
                    inside ^ crate::geom::contains(&ring, point)
                }),
                _ => false,
            })
    })
}

#[test]
fn plan_survey_shows_a_wall_top_only_when_the_cut_plane_can_see_it() {
    use crate::geom::P2;
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points":[[0,0],[6000,0]],"height":900})));
    let id = plan_survey(&mut s, w, [[1000, -60], [2000, -60], [2000, 60], [1000, 60]]);
    let check = |s: &Session| plan_survey_fills(&render::plan(&s.model, 100000, 900, 600), id, P2(1500.0, 0.0));
    assert!(check(&s), "the low wall's surveyed top is visible");
    run(&mut s, "modify", json!({"id":100000,"view_range":{"cut":600}}));
    assert!(!check(&s), "the plan cuts the wall below its surveyed top");
    run(&mut s, "modify", json!({"id":100000,"view_range":{"cut":1200}}));
    run(&mut s, "graphics", json!({"view":100000,"hide_elements":[w]}));
    assert!(!check(&s), "the hidden host also hides its survey");
}

#[test]
fn plan_survey_remains_visible_over_a_themed_floor_part() {
    use crate::geom::P2;
    let mut s = Session::new();
    let floor = first(&run(&mut s, "floor", json!({"boundary":[[0,0],[6000,0],[6000,5000],[0,5000]]})));
    let survey = plan_survey(&mut s, floor, [[1000, 1000], [5000, 1000], [5000, 4000], [1000, 4000]]);
    let part = first(&run(&mut s, "create_parts", json!({"ids":[floor]})));
    run(&mut s, "graphics", json!({"view":100000,"parts_visibility":"parts"}));
    run(&mut s, "theme", json!({"view":100000,"by":"Decay_Pathology","colors":{"":"#8090a0"}}));
    run(&mut s, "colour_fill", json!({"view":100000,"by":"Condition","colors":{"Crust":"#102030"}}));

    let drawing = render::plan(&s.model, 100000, 900, 600);
    assert!(drawing.owners.contains(&Some(part)));
    assert!(!drawing.owners.contains(&Some(floor)));
    let pixels = tiny_skia::Pixmap::decode_png(&render::png(&drawing).unwrap()).unwrap();
    let pixel = |point| {
        let (x, y) = drawing.view.px(point);
        let color = pixels.pixel(x as u32, y as u32).unwrap();
        [color.red(), color.green(), color.blue()]
    };
    assert_eq!(pixel(P2(2000.0, 2600.0)), [16, 32, 48], "the survey patch is visible over the part");
    assert_eq!(pixel(P2(600.0, 2600.0)), [128, 144, 160], "the theme colours the part outside the survey");

    let cover = first(&run(&mut s, "floor", json!({"boundary":[[3200,1300],[4600,1300],[4600,3700],[3200,3700]],"offset":600})));
    run(&mut s, "create_parts", json!({"ids":[cover]}));
    let drawing = render::plan(&s.model, 100000, 900, 600);
    assert!(!drawing.owners.contains(&Some(cover)));
    assert!(!plan_survey_fills(&drawing, survey, P2(3900.0, 2500.0)), "an overlying part hides the survey");
    assert!(plan_survey_fills(&drawing, survey, P2(1500.0, 2500.0)), "the exposed patch remains visible");

    run(&mut s, "graphics", json!({"view":100000,"hide_elements":[floor]}));
    let drawing = render::plan(&s.model, 100000, 900, 600);
    assert!(!drawing.owners.contains(&Some(survey)), "hiding the host also hides its survey");
}

#[test]
fn plan_survey_keeps_floor_openings_and_respects_an_opaque_cover() {
    use crate::geom::P2;
    let mut s = Session::new();
    let f = first(&run(
        &mut s,
        "floor",
        json!({
            "boundary":[[0,0],[6000,0],[6000,5000],[0,5000]],
            "openings":[[[2000,2000],[3000,2000],[3000,3000],[2000,3000]]]
        }),
    ));
    let id = plan_survey(&mut s, f, [[1000, 1000], [5000, 1000], [5000, 4000], [1000, 4000]]);
    let check = |s: &Session, p| plan_survey_fills(&render::plan(&s.model, 100000, 900, 600), id, p);
    assert!(check(&s, P2(1500.0, 2500.0)), "the floor finish is present");
    assert!(!check(&s, P2(2500.0, 2500.0)), "the host opening stays clear");
    let cover = first(&run(&mut s, "floor", json!({"boundary":[[3200,1300],[4600,1300],[4600,3700],[3200,3700]],"offset":600})));
    assert!(!check(&s, P2(3900.0, 2500.0)), "a floor above the area hides it");
    assert!(check(&s, P2(1500.0, 2500.0)), "the exposed patch remains");
    run(&mut s, "graphics", json!({"view":100000,"hide_elements":[cover]}));
    assert!(check(&s, P2(3900.0, 2500.0)), "hiding the cover restores the area");
}

#[test]
fn plan_survey_draws_a_sloped_roof_and_column_top_with_shared_export_colour() {
    use crate::geom::P2;
    let mut s = Session::new();
    let roof = first(&run(
        &mut s,
        "roof",
        json!({
            "level":100000,"boundary":[[0,0],[7000,0],[7000,5000],[0,5000]],"slope":30
        }),
    ));
    let patch = plan_survey(&mut s, roof, [[2600, 500], [3800, 500], [3800, 1200], [2600, 1200]]);
    let column = first(&run(&mut s, "column", json!({"at":[10000,3000],"height":900})));
    let top = plan_survey(&mut s, column, [[9960, 2960], [10040, 2960], [10040, 3040], [9960, 3040]]);
    let colors = run(&mut s, "colour_fill", json!({"view":100000,"by":"Condition","colors":{"Crust":"#102030"},"legend":[-1000,6000]}));
    assert_eq!(colors["rows"][0]["count"], 2);
    let d = render::plan(&s.model, 100000, 1200, 800);
    assert!(plan_survey_fills(&d, patch, P2(3100.0, 800.0)));
    assert!(plan_survey_fills(&d, top, P2(10000.0, 3000.0)));
    assert!(
        d.prims
            .iter()
            .zip(&d.owners)
            .any(|(p, id)| *id == Some(patch) && p.paint().iter().any(|p| matches!(p, Prim::Fill { color: Rgb(16, 32, 48), .. })))
    );
    assert!(render::svg(&d).contains("#102030"));
    let mut page = crate::pdf::Page::new(&d, P2(300.0, 200.0));
    page.place = Some(crate::pdf::Place { k: 0.25, at: P2(0.0, 0.0), clip: None });
    let pdf = crate::pdf::document(&[page], &Default::default()).unwrap();
    let screen = tiny_skia::Pixmap::decode_png(&render::png(&d).unwrap()).unwrap();
    let (x, y) = d.view.px(P2(3100.0, 800.0));
    let color = screen.pixel(x as u32, y as u32).unwrap();
    assert_eq!([color.red(), color.green(), color.blue()], [16, 32, 48]);
    let mut printed = None;
    crate::pdf_in::thumbnails(pdf, 1000, |_, w, h, rgba| {
        let x = (x * w as f32 / d.view.width as f32) as usize;
        let y = (y * h as f32 / d.view.height as f32) as usize;
        let offset = 4 * (y * w as usize + x);
        printed = Some([rgba[offset], rgba[offset + 1], rgba[offset + 2]]);
        false
    })
    .unwrap();
    assert_eq!(printed, Some([16, 32, 48]));
}

#[test]
fn plan_survey_fills_are_below_room_tags_grids_and_floor_edges() {
    let mut s = Session::new();
    run(&mut s, "wall", json!({"points":[[0,0],[6000,0],[6000,5000],[0,5000]],"closed":true}));
    let f = first(&run(&mut s, "floor", json!({"boundary":[[0,0],[6000,0],[6000,5000],[0,5000]]})));
    let patch = plan_survey(&mut s, f, [[1000, 1000], [5000, 1000], [5000, 4000], [1000, 4000]]);
    let room = first(&run(&mut s, "room", json!({"point":[3000,2500],"name":"Office"})));
    let grid = first(&run(&mut s, "grid", json!({"start":[2000,0],"end":[2000,5000]})));
    let d = render::plan(&s.model, 100000, 900, 600);
    let fill = d
        .paint_prims()
        .filter(|(index, p)| d.owners[*index] == Some(patch) && matches!(p, Prim::Fill { .. }))
        .map(|(index, _)| index)
        .max()
        .unwrap();
    for (id, name) in [(room, "room tag"), (grid, "grid"), (f, "floor edge")] {
        assert!(d.paint_prims().any(|(index, p)| d.owners[index] == Some(id) && matches!(p, Prim::Line { .. })));
        assert!(
            d.paint_prims()
                .filter(|(index, p)| d.owners[*index] == Some(id) && matches!(p, Prim::Line { .. }))
                .all(|(index, _)| fill < index),
            "{name} is below the survey fill"
        );
    }
}

#[test]
fn plan_survey_keeps_all_exposed_slanted_outline_spans() {
    use crate::geom::{self, P2};
    let mut s = Session::new();
    let f = first(&run(&mut s, "floor", json!({"boundary":[[0,0],[6000,0],[6000,6000],[0,6000]]})));
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let outline = [P2(-1800.0, -1800.0), P2(1800.0, -1800.0), P2(1800.0, 1800.0), P2(-1800.0, 1800.0)]
        .map(|P2(x, y)| P2(3000.0 + x * cos - y * sin, 3000.0 + x * sin + y * cos));
    let patch = first(&run(
        &mut s,
        "survey_area",
        json!({
            "host":f,"face":"top","outline":outline.map(|p| [p.0,p.1]),"condition":"crust"
        }),
    ));
    run(&mut s, "floor", json!({"boundary":[[3000,0],[6000,0],[6000,6000],[3000,6000]],"offset":600}));
    let d = render::plan(&s.model, 100000, 900, 600);
    let millimetres: f64 = d
        .paint_prims()
        .filter(|(i, _)| d.owners[*i] == Some(patch))
        .map(|(_, p)| match p {
            Prim::Line { pts, .. } => pts.windows(2).map(|p| f64::from((p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)) / d.view.scale).sum(),
            _ => 0.0,
        })
        .sum();
    let expected: f64 = geom::ring_edges(&outline)
        .map(|(a, b)| match (a.0 <= 3000.0, b.0 <= 3000.0) {
            (true, true) => a.dist(b),
            (false, false) => 0.0,
            (true, false) => a.dist(b) * (3000.0 - a.0) / (b.0 - a.0),
            (false, true) => a.dist(b) * (3000.0 - b.0) / (a.0 - b.0),
        })
        .sum();
    assert!((millimetres - expected).abs() < 1.0, "visible outline: {millimetres:.1} mm, expected {expected:.1} mm");
}

#[test]
fn plan_callout_survey_legend_counts_only_its_visible_areas() {
    let mut s = Session::new();
    let f = first(&run(&mut s, "floor", json!({"boundary":[[0,0],[6000,0],[6000,5000],[0,5000]]})));
    let a = plan_survey(&mut s, f, [[500, 500], [1500, 500], [1500, 1500], [500, 1500]]);
    let b = plan_survey(&mut s, f, [[3500, 500], [4500, 500], [4500, 1500], [3500, 1500]]);
    let detail = first(&run(&mut s, "detail_view", json!({"parent":100000,"region":[[0,0],[2500,2500]],"name":"Plan corner"})));
    let legend = run(&mut s, "colour_fill", json!({"view":detail,"by":"Condition","colors":{"Crust":"#102030"},"legend":[100,2400]}));
    let d = render::plan(&s.model, detail, 900, 600);
    assert!(d.owners.contains(&Some(a)));
    assert!(!d.owners.contains(&Some(b)));
    assert_eq!(legend["rows"][0]["count"], 1);
}

#[test]
fn plan_survey_roof_is_seen_from_above_and_fades_between_bottom_and_depth() {
    use crate::geom::P2;
    use crate::graphics::Fade;
    let mut s = Session::new();
    let roof = first(&run(&mut s, "roof", json!({"level":100000,"boundary":[[0,0],[7000,0],[7000,5000],[0,5000]],"slope":30})));
    let patch = plan_survey(&mut s, roof, [[2600, 500], [3800, 500], [3800, 1200], [2600, 1200]]);
    let probe = P2(3100.0, 800.0);
    assert!(!plan_survey_fills(&render::plan(&s.model, 100001, 900, 600), patch, probe));
    run(&mut s, "modify", json!({"id":100001,"view_range":{"depth":0,"depth_from":"below"}}));
    run(&mut s, "halftone", json!({"fade":80}));
    run(&mut s, "colour_fill", json!({"view":100001,"by":"Condition","colors":{"Crust":"#102030"}}));
    let d = render::plan(&s.model, 100001, 900, 600);
    assert!(plan_survey_fills(&d, patch, probe));
    let faded = Fade(80).apply(Rgb(16, 32, 48));
    assert!(
        d.paint_prims().any(|(i, p)| d.owners[i] == Some(patch) && matches!(p, Prim::Fill { color, .. } if *color == faded)),
        "only the area below the upper plan's bottom is faded"
    );
}

#[test]
fn plan_survey_dxf_keeps_the_coloured_floor_patch_and_its_hole() {
    use crate::dxf::{Color, Shape};
    use crate::geom::{self, P2};
    let mut s = Session::new();
    let f = first(&run(
        &mut s,
        "floor",
        json!({
            "boundary":[[0,0],[6000,0],[6000,5000],[0,5000]],"openings":[[[2000,2000],[3000,2000],[3000,3000],[2000,3000]]]
        }),
    ));
    plan_survey(&mut s, f, [[1000, 1000], [5000, 1000], [5000, 4000], [1000, 4000]]);
    run(&mut s, "colour_fill", json!({"view":100000,"by":"Condition","colors":{"Crust":"#102030"}}));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("survey.dxf");
    let export = run(&mut s, "export", json!({"format":"dxf","view":100000,"path":path}));
    assert_eq!(export["written"].as_array().unwrap().len(), 1);
    let drawing = crate::dxf::read(&std::fs::read(path).unwrap()).unwrap();
    let filled = |q| {
        drawing.entities.iter().filter(|e| e.color == Color::True(16, 32, 48)).any(|e| match &e.shape {
            Shape::Fill { rings, solid: true } => rings.iter().any(|r| geom::contains(r, q)),
            _ => false,
        })
    };
    assert!(filled(P2(1500.0, 2500.0)));
    assert!(!filled(P2(2500.0, 2500.0)));
}

#[test]
fn plan_survey_respects_a_visible_component_extending_above_the_cut() {
    use crate::geom::P2;
    let mut s = Session::new();
    let f = first(&run(&mut s, "floor", json!({"boundary":[[0,0],[6000,0],[6000,5000],[0,5000]]})));
    let patch = plan_survey(&mut s, f, [[1000, 1000], [5000, 1000], [5000, 4000], [1000, 4000]]);
    run(
        &mut s,
        "family",
        json!({
            "name":"Cover","category":"generic","types":{"Default":{}},
            "forms":[{"profile":[[-300,-300],[300,-300],[300,300],[-300,300]],"to":1800}]
        }),
    );
    let cover = first(&run(&mut s, "component", json!({"family":"Cover","type":"Default","at":[2000,2000]})));
    let at = P2(2000.0, 2000.0);
    assert!(!plan_survey_fills(&render::plan(&s.model, 100000, 900, 600), patch, at));
    run(&mut s, "graphics", json!({"view":100000,"hide_elements":[cover]}));
    assert!(plan_survey_fills(&render::plan(&s.model, 100000, 900, 600), patch, at));
}

// Sum the drawn strokes, not the boundaries of a narrow filled ribbon.
fn crack_ink(d: &render::Drawing, id: Id, expected: Option<Rgb>) -> f64 {
    d.paint_prims()
        .filter(|(i, _)| d.owners[*i] == Some(id))
        .map(|(_, p)| {
            let Prim::Line { pts, color, width, closed, .. } = p else { return 0. };
            assert!(!closed && *width > 0.0, "an open stroke with a pen");
            if let Some(c) = expected {
                assert_eq!(*color, c);
            } else {
                assert_ne!(*color, rgb(NOT_SET));
            }
            pts.windows(2).map(|p| f64::from((p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)) / d.view.scale).sum::<f64>()
        })
        .sum()
}

#[test]
fn crack_elevation_has_continuous_coloured_open_strokes_on_a_battered_wall() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points":[[0,0],[4000,0]],"height":3000})));
    run(&mut s, "batter", json!({"id":w,"face":"exterior","top":300}));
    let v = first(&run(&mut s, "elevation", json!({"on":w,"at":[2000,3000]})));
    let mut add =
        |points: Value| first(&run(&mut s, "survey_area", json!({"host":w,"face":"exterior","outline":points,"crack":{"width_mm":0.25}})));
    let vertical = add(json!([[500, 500], [500, 1500]]));
    let stepped = add(json!([[1000, 400], [1300, 400], [1300, 800], [1600, 800], [1600, 1200]]));
    let legend = run(&mut s, "colour_fill", json!({"view":v,"by":"Crack Width","legend":true,"colors":{"0.25 mm":"#a01234"}}));
    assert_eq!(legend["count"], 2);
    let d = render::section(&s.model, v, render::section_fit(&s.model, v, 1600, 800));
    for (id, length) in [(vertical, 1000.), (stepped, 1400.)] {
        let ink = crack_ink(&d, id, Some(Rgb(160, 18, 52)));
        assert!((ink - length).abs() < 0.1, "expected {length} mm of visible ink, got {ink}");
    }
}

#[test]
fn crack_fine_samples_remain_visible_until_occluded_and_the_legend_agrees() {
    let (mut s, w, _, _, v) = surveyed();
    let points: Vec<_> = (0..=5000).map(|i| [3000., 500. + 0.15 * f64::from(i)]).collect();
    let id = first(&run(&mut s, "survey_area", json!({"host":w,"face":"exterior","outline":points,"crack":{"width_mm":0.25}})));
    let legend = run(&mut s, "colour_fill", json!({"view":v,"by":"Crack Width","legend":true}));
    assert_eq!(legend["count"], 1);
    let draw = |s: &Session| render::section(&s.model, v, render::section_fit(&s.model, v, 1600, 800));
    assert!((crack_ink(&draw(&s), id, None) - 750.).abs() < 0.1);
    run(&mut s, "wall", json!({"points":[[2000,1500],[4000,1500]],"height":3000}));
    assert!(!draw(&s).owners.contains(&Some(id)));
    let legend = run(&mut s, "colour_fill", json!({"view":v}));
    assert_eq!(legend["count"], 0, "{legend}");
    assert_eq!(legend["length_m"].to_string(), "0.0");
}

#[test]
fn crack_plan_has_default_ink_and_mapped_edges_match_the_surface_in_3d() {
    let mut s = Session::new();
    let f = first(&run(&mut s, "floor", json!({"boundary":[[0,0],[6000,0],[6000,3000],[0,3000]]})));
    let id = first(&run(
        &mut s,
        "survey_area",
        json!({"host":f,"face":"top","outline":[[500,500],[800,500],[800,900]],"crack":{"width_mm":0.25}}),
    ));
    let legend = run(&mut s, "colour_fill", json!({"view":"{3D}","by":"Crack Width","legend":true,"colors":{"0.25 mm":"#bc6123"}}));
    assert_eq!(legend["count"], 1);
    let look = Look::of_3d(&s.model);
    assert_eq!(look.edge(id, Rgb(0, 0, 0)), Rgb(188, 97, 35));
    let scene = crate::view3d::Scene::new(&s.model);
    let mut facets = scene.facets(&look).filter(|f| f.owner == id).peekable();
    assert!(facets.peek().is_some() && facets.all(|f| f.color == Rgb(188, 97, 35)));
    let plan = render::plan(&s.model, 100000, 1200, 800);
    let ink = crack_ink(&plan, id, None);
    assert!((ink - 700.).abs() < 0.1, "{ink}");
}

#[test]
fn crack_width_legend_sorts_numbers_and_normalises_observation_terms() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points":[[0,0],[6000,0]],"height":3000})));
    for (x, width, term) in [(500, 0.25, "vertical"), (1500, 10., " vertical "), (2500, 2., "vertical")] {
        run(
            &mut s,
            "survey_area",
            json!({"host":w,"face":"exterior","outline":[[x,500],[x,1500]],"crack":{"width_mm":width,"direction":term}}),
        );
    }
    let widths = run(&mut s, "colour_fill", json!({"view":"{3D}","by":"Crack Width"}));
    assert_eq!(widths["rows"][1]["value"], "2 mm", "{widths}");
    let terms = run(&mut s, "colour_fill", json!({"view":"{3D}","by":"Crack Direction"}));
    assert_eq!(terms["rows"][0]["count"], 3, "{terms}");
}

#[test]
fn crack_at_a_mitred_end_only_reports_a_true_overrun() {
    let (mut s, w, _, _, _) = surveyed();
    let mut add = |u| first(&run(&mut s, "survey_area", json!({"host":w,"face":"exterior","outline":[[5000,1000],[u,1000]],"crack":{}})));
    let at_end = add(6000);
    run(&mut s, "wall", json!({"points":[[6000,0],[6000,4000]],"height":3000}));
    assert!(s.model.survey_resolved(area(&s, at_end)).conflict.is_none());
    let over = first(&run(&mut s, "survey_area", json!({"host":w,"face":"exterior","outline":[[5000,1000],[6200,1000]],"crack":{}})));
    assert!(s.model.survey_resolved(area(&s, over)).conflict.is_some());
}

fn crack_and_crust(plan: bool, crack_first: bool) -> (Session, Id, Id, Id) {
    let mut s = Session::new();
    let (host, view, face) = if plan {
        let f = first(&run(&mut s, "floor", json!({"boundary":[[0,0],[6000,0],[6000,3000],[0,3000]]})));
        (f, 100000, "top")
    } else {
        let w = first(&run(&mut s, "wall", json!({"points":[[0,0],[6000,0]],"height":3000})));
        let v = first(&run(&mut s, "elevation", json!({"on":w,"at":[3000,3000]})));
        (w, v, "exterior")
    };
    let crack = json!({"host":host,"face":face,"outline":[[1200,800],[1800,1200]],"crack":{"width_mm":2}});
    let crust = json!({"host":host,"face":face,"outline":[[1000,500],[2000,500],[2000,1500],[1000,1500]],"condition":"crust"});
    let inputs = if crack_first { [crack, crust] } else { [crust, crack] };
    let [a, b] = inputs.map(|p| first(&run(&mut s, "survey_area", p)));
    let (crack, crust) = if crack_first { (a, b) } else { (b, a) };
    (s, view, crack, crust)
}

#[test]
fn crack_ink_over_crust_is_independent_of_order_in_plan_and_elevation() {
    for plan in [false, true] {
        for crack_first in [true, false] {
            let (mut s, view, crack, crust) = crack_and_crust(plan, crack_first);
            let result = run(&mut s, "colour_fill", json!({"view":view,"by":"Crack Width","legend":true,"colors":{"2 mm":"#a01234"}}));
            assert_eq!(result["count"], 1);
            let m = &s.model;
            let d = if plan { render::plan(m, view, 1200, 800) } else { render::section(m, view, render::section_fit(m, view, 1200, 800)) };
            let fill = d.owners.iter().rposition(|id| *id == Some(crust)).unwrap();
            let line = d.owners.iter().position(|id| *id == Some(crack)).unwrap();
            assert!(line > fill, "plan={plan}, crack first={crack_first}: stroke {line} obscured by area {fill}");
            assert!((crack_ink(&d, crack, Some(Rgb(160, 18, 52))) - 600_f64.hypot(400.)).abs() < 0.1);
        }
    }
}

#[test]
fn crack_ink_over_crust_is_visible_on_the_3d_wall_in_both_orders() {
    for crack_first in [true, false] {
        let (mut s, _, crack, crust) = crack_and_crust(false, crack_first);
        run(&mut s, "colour_fill", json!({"view":"{3D}","by":"Crack Width","colors":{"2 mm":"#a01234"}}));
        let m = &s.model;
        let look = Look::of_3d(m);
        let scene = crate::view3d::Scene::new(m);
        let cam = scene.fit_in(70., 20., 1500, 1000, &look);
        let image = scene.render_in(&cam, &[], &look);
        let ink = image.rgba.as_chunks::<4>().0.iter().filter(|px| px[..3] == [160, 18, 52]).count();
        assert!(ink > 30, "{ink} coloured pixels over crust, crack first={crack_first}");
        let offset = |id| m.survey_decal(area(&s, id))[0][0][1];
        assert!(offset(crack) > offset(crust));
    }
}

#[test]
fn crack_length_legend_groups_by_displayed_mm_but_totals_the_measured_paths() {
    let (mut s, w, _, _, view) = surveyed();
    for (x, length) in [(500, 1000.), (1500, 1000.3), (2500, 1000.4), (3500, 1000.6)] {
        run(&mut s, "survey_area", json!({"host":w,"face":"exterior","outline":[[x,500],[x,500.+length]],"crack":{}}));
    }
    let legend = run(&mut s, "colour_fill", json!({"view":view,"by":"Crack Length","legend":true,"colors":{"1 m":"#a01234"}}));
    let rows = legend["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0]["value"], "1 m");
    assert_eq!(rows[0]["color"], json!([160, 18, 52]));
    assert_eq!(rows[0]["count"], 3);
    assert_eq!(rows[0]["length_m"], 3.0007);
    assert_eq!(rows[1]["value"], "1.001 m");
    assert_eq!(legend["length_m"], 4.0013);
}

thread_local! {
    pub(crate) static SECTION_SCENES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static SECTION_COVERS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn crack_legend_fit_prepares_foreground_once_and_hit_testing_reuses_the_drawing() {
    let (mut s, w, _, _, v) = surveyed();
    for x in (1000..5000).step_by(400) {
        run(&mut s, "survey_area", json!({"host":w,"face":"exterior","outline":[[x,400],[x,1400]],"crack":{"width_mm":2}}));
    }
    run(&mut s, "wall", json!({"points":[[2000,1500],[4000,1500]],"height":3000}));
    for field in ["Crack Width", "Condition"] {
        let map = run(&mut s, "colour_fill", json!({"view":v,"by":field,"legend":true}));
        if field == "Crack Width" {
            assert_eq!(map["count"], 5);
        }
        SECTION_SCENES.set(0);
        SECTION_COVERS.set(0);
        let at = render::section_fit(&s.model, v, 1600, 800);
        assert_eq!(SECTION_SCENES.get(), 1, "{field}: a fit must not build the scene for each scale");
        assert_eq!(SECTION_COVERS.get(), 1, "{field}: foreground shared by all paths");
        SECTION_COVERS.set(0);
        let drawing = render::section(&s.model, v, at);
        assert_eq!(SECTION_COVERS.get(), 1, "{field}: preparing the foreground when painting");
        SECTION_SCENES.set(0);
        assert_eq!(render::legend_boxes(&s.model, v, &drawing).len(), 1);
        assert_eq!(SECTION_SCENES.get(), 0, "legend hit testing must not rebuild the scene");
    }
}
