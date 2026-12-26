//! What a sheet prints of the views it holds: all each view draws but its own title, its legends among it, in the frame.

use serde_json::{Value, json};

use crate::decay::Decay;
use crate::engine::Session;
use crate::geom::P2;
use crate::model::Id;
use crate::render::{self, Drawing, PAPER, Prim, Rgb};
use crate::sheet;

const PLAN: Id = 100000;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn first(v: &Value) -> Id {
    v["ids"].get(0).or(Some(&v["id"])).and_then(Value::as_u64).unwrap()
}

/// A wall, its exterior to the south, and a floor, a metre square of crust on each, and an elevation of the wall from there:
/// the elevation.
fn surveyed() -> (Session, Id) {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[6000, 0], [0, 0]], "height": 3000})));
    let square = |x: i32, y: i32| json!([[x, y], [x + 1000, y], [x + 1000, y + 1000], [x, y + 1000]]);
    run(&mut s, "survey_area", json!({"host": w, "face": "exterior", "outline": square(1000, 500), "condition": "crust"}));
    let f = first(&run(&mut s, "floor", json!({"boundary": [[0, 500], [6000, 500], [6000, 5000], [0, 5000]]})));
    run(&mut s, "survey_area", json!({"host": f, "face": "top", "outline": square(500, 1000), "condition": "crust"}));
    let e = first(&run(&mut s, "elevation", json!({"on": w, "at": [3000, -3000]})));
    (s, e)
}

/// `view` coloured by condition, its legend at `at`: its id.
fn legend(s: &mut Session, view: Value, at: Value) -> Id {
    run(s, "colour_fill", json!({"view": view, "by": "Condition", "legend": at}))["view"].as_u64().unwrap()
}

/// `view` on a sheet of its own at 1 : `scale`: the sheet and its viewport.
fn placed(s: &mut Session, view: Id, scale: f64) -> (Id, Id) {
    let sheet = first(&run(s, "sheet", json!({"size": "A0"})));
    let view = s.model.view_name(view).unwrap().to_string();
    let vp = first(&run(s, "place", json!({"sheet": sheet, "view": view, "scale": scale})));
    (sheet, vp)
}

type Corners = ((f32, f32), (f32, f32));

/// The legends `owner` prints in `d`: each a paper filled under a frame stroked round it, its top left and its bottom right.
fn legends(d: &Drawing, owner: Option<Id>) -> Vec<Corners> {
    let its = || d.prims.iter().zip(&d.owners).filter(move |(_, o)| **o == owner).map(|(p, _)| p);
    let framed = |ring: &Vec<(f32, f32)>| its().any(|p| matches!(p, Prim::Line { pts, closed: true, .. } if pts == ring));
    its()
        .filter_map(|p| match p {
            // Four corners: a detail's or an elevation's bubble is round.
            Prim::Fill { rings, color } if *color == PAPER && rings[0].len() == 4 && framed(&rings[0]) => Some((rings[0][0], rings[0][2])),
            _ => None,
        })
        .collect()
}

fn inside((lo, hi): Corners, (a, b): Corners) -> bool {
    a.0 - 0.5 <= lo.0 && a.1 - 0.5 <= lo.1 && hi.0 <= b.0 + 0.5 && hi.1 <= b.1 + 0.5
}

/// Where viewport `vp` stands on its sheet.
fn frame(s: &Session, vp: Id) -> Corners {
    let (view, at) = sheet::frame(&s.model, vp).unwrap();
    (at, (at.0 + view.width as f32, at.1 + view.height as f32))
}

#[test]
fn a_sheet_and_its_pdf_print_the_legend_of_each_view_they_hold() {
    let (mut s, e) = surveyed();
    let views = [
        legend(&mut s, json!(e), json!([0, 4500])),
        legend(&mut s, json!(PLAN), json!([-2500, 6000])),
        legend(&mut s, json!("{3D}"), json!([10, 10])),
    ];
    let [r, g, b] = Decay::Crust.colour().unwrap();
    for view in views {
        let (page, vp) = placed(&mut s, view, 50.0);
        let d = sheet::draw(&s.model, page).unwrap();
        let printed = legends(&d, Some(vp));
        assert_eq!(printed.len(), 1, "{view}: its legend, the viewport's to pick");
        let swatch = d.prims.iter().any(|p| match p {
            Prim::Fill { rings, color } => *color == Rgb(r, g, b) && inside((rings[0][0], rings[0][2]), printed[0]),
            _ => false,
        });
        assert!(swatch, "{view}: the colour it keys");
        // Exported alone, the view keeps it too: no element's.
        assert_eq!(legends(&sheet::draw_view(&s.model, view, 50.0).unwrap(), None).len(), 1, "{view}: alone");
        // Each of its lines and letters a stroke of the PDF's page.
        let paper = s.model.sheet_paper(page).unwrap();
        let strokes = |s: &Session| {
            let d = sheet::draw(&s.model, page).unwrap();
            crate::pdf::contents(&d, paper).0.lines().filter(|l| *l == "S").count()
        };
        let with = strokes(&s);
        run(&mut s, "colour_fill", json!({"view": view, "legend": null}));
        assert!(with > strokes(&s) + 10, "{view}: {with} strokes with the legend, {} without", strokes(&s));
        assert!(legends(&sheet::draw(&s.model, page).unwrap(), Some(vp)).is_empty(), "{view}: turned off");
    }
}

#[test]
fn a_legend_stands_in_its_views_frame_at_every_scale() {
    let (mut s, e) = surveyed();
    // Out past what each view shows, up and to the left; a detail's at its region's corner.
    let detail = |s: &mut Session, parent: Id, region: Value, name: &str| {
        first(&run(s, "detail_view", json!({"parent": parent, "region": region, "scale": 20, "name": name})))
    };
    let of_plan = detail(&mut s, PLAN, json!([[400, 900], [1600, 2100]]), "Floor detail");
    let of_wall = detail(&mut s, e, json!([[900, 400], [2100, 1600]]), "Wall detail");
    let mut views = vec![(e, json!([-3000, 5000])), (PLAN, json!([5500, 5200])), (of_plan, json!(true)), (of_wall, json!(true))];
    let three = legend(&mut s, json!("{3D}"), json!([10, 10]));
    views.push((three, json!([10, 10])));
    for (view, at) in &views {
        legend(&mut s, json!(view), at.clone());
        for scale in [10.0, 50.0, 200.0, 500.0] {
            let (page, vp) = placed(&mut s, *view, scale);
            let printed = legends(&sheet::draw(&s.model, page).unwrap(), Some(vp));
            let frame = frame(&s, vp);
            assert_eq!(printed.len(), 1, "{view} at 1 : {scale}");
            assert!(inside(printed[0], frame), "{view} at 1 : {scale}: {:?} in {frame:?}", printed[0]);
            run(&mut s, "delete", json!({"ids": [page]}));
        }
    }
}

#[test]
fn a_plan_turned_to_true_north_keeps_its_legend_in_its_frame() {
    let (mut s, _) = surveyed();
    legend(&mut s, json!(PLAN), json!([5500, 5200]));
    for turn in [30.0, 90.0, 200.0] {
        run(&mut s, "location", json!({"name": "Internal", "angle": turn}));
        run(&mut s, "graphics", json!({"view": PLAN, "orientation": "true_north"}));
        assert_ne!(render::view_angle(&s.model, PLAN), 0.0);
        let (page, vp) = placed(&mut s, PLAN, 200.0);
        let printed = legends(&sheet::draw(&s.model, page).unwrap(), Some(vp));
        let frame = frame(&s, vp);
        assert!(inside(printed[0], frame), "turned {turn}: {:?} in {frame:?}", printed[0]);
        run(&mut s, "delete", json!({"ids": [page]}));
    }
}

#[test]
fn a_3d_view_on_a_sheet_stands_its_model_clear_of_its_legend() {
    let (mut s, _) = surveyed();
    let three = legend(&mut s, json!("{3D}"), json!([10, 10]));
    // The levels' lines reach past the model, off the picture and under the legend.
    run(&mut s, "graphics", json!({"view": three, "hide": ["level"]}));
    for scale in [50.0, 200.0] {
        let (page, vp) = placed(&mut s, three, scale);
        let d = sheet::draw(&s.model, page).unwrap();
        let (lo, hi) = legends(&d, Some(vp))[0];
        let picture = d.prims.iter().zip(&d.owners).find_map(|(p, o)| match p {
            Prim::Image { at, width, height, rgba, .. } if *o == Some(vp) => Some((*at, *width, *height, rgba)),
            _ => None,
        });
        let (at, w, h, rgba) = picture.unwrap();
        let pixel = |x: u32, y: u32| &rgba[((y * w + x) * 4) as usize..][..4];
        let empty = pixel(0, 0);
        let covered = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|&(x, y)| pixel(x, y) != empty)
            .filter(|&(x, y)| {
                let (px, py) = (at.0 + x as f32, at.1 + y as f32);
                lo.0 <= px && px <= hi.0 && lo.1 <= py && py <= hi.1
            })
            .count();
        assert_eq!(covered, 0, "1 : {scale}: pixels of the model under the legend");
        assert!((0..h).any(|y| (0..w).any(|x| pixel(x, y) != empty)), "the model is drawn");
        run(&mut s, "delete", json!({"ids": [page]}));
    }
}

#[test]
fn a_sheet_prints_all_a_view_draws_but_its_own_title() {
    let (mut s, e) = surveyed();
    // A hidden door leaves its opening in the wall, no element's.
    let d = first(&run(&mut s, "door", json!({"at": [3000, 0]})));
    run(&mut s, "graphics", json!({"view": PLAN, "hide": ["door"]}));
    let view = sheet::framing(&s.model, PLAN, 50.0).unwrap();
    let drawn = render::draw_at(&s.model, PLAN, view, 1.0);
    assert!(drawn.owners.contains(&None) && !drawn.owners.contains(&Some(d)), "the opening, not the door");
    let printed = sheet::draw_view(&s.model, PLAN, 50.0).unwrap();
    assert_eq!(printed.owners, drawn.owners, "the plan");
    // An elevation letters its name on the screen and in an image; a sheet titles it under its frame.
    let view = sheet::framing(&s.model, e, 50.0).unwrap();
    let screen = render::section(&s.model, e, view);
    assert_eq!(screen.owners.last(), Some(&None), "its name, last");
    let paper = render::section_at(&s.model, e, view, 1.0);
    assert!(!paper.owners.contains(&None), "all it draws on paper is an element's");
    let printed = sheet::draw_view(&s.model, e, 50.0).unwrap();
    assert_eq!(printed.owners.iter().flatten().count(), paper.owners.len());
}

#[test]
fn a_photo_on_a_face_prints_with_its_elevation() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, e) = surveyed();
    run(&mut s, "save", json!({"path": dir.path().join("site.bimcraft")}));
    let mut photo = tiny_skia::Pixmap::new(32, 16).unwrap();
    photo.fill(tiny_skia::Color::from_rgba8(32, 125, 215, 255));
    photo.save_png(dir.path().join("survey.png")).unwrap();
    let host = s.model.elements.iter().find(|(_, e)| e.category() == "wall").map(|(id, _)| *id).unwrap();
    let controls = json!([{"pixel": [0, 0], "uv": [3000, 2500]}, {"pixel": [32, 0], "uv": [5000, 2500]}]);
    run(&mut s, "face_image", json!({"host": host, "face": "exterior", "path": "survey.png", "controls": controls, "opacity": 1}));
    let blue = |d: &Drawing| {
        d.prims.iter().any(|p| match p {
            Prim::Image { rgba, .. } => {
                rgba.as_chunks::<4>().0.iter().any(|c| c[0] < 60 && (100..150).contains(&c[1]) && c[2] > 190 && c[3] > 0)
            }
            _ => false,
        })
    };
    let view = sheet::framing(&s.model, e, 50.0).unwrap();
    assert!(blue(&render::section(&s.model, e, view)), "on the screen");
    let (page, _) = placed(&mut s, e, 50.0);
    assert!(blue(&sheet::draw(&s.model, page).unwrap()), "on the sheet");
}

#[test]
fn a_detail_of_an_elevation_prints_what_its_region_holds() {
    let (mut s, e) = surveyed();
    let area = s.model.elements.iter().find(|(_, e)| e.category() == "surveyarea").map(|(id, _)| *id).unwrap();
    let extent = |d: &Drawing| {
        let mut points = d
            .prims
            .iter()
            .zip(&d.owners)
            .filter(|(_, o)| **o == Some(area))
            .flat_map(|(p, _)| match p {
                Prim::Fill { rings, .. } => rings.concat(),
                _ => Vec::new(),
            })
            .collect::<Vec<_>>();
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        (points[0].0, points[points.len() - 1].0)
    };
    // Where the elevation sees the crust, along its line: a region 100 mm wider each way.
    let view = render::section_fit(&s.model, e, 1200, 800);
    let (a, b) = extent(&render::section(&s.model, e, view));
    let (from, to) = (view.mm((a, 0.0)).0, view.mm((b, 0.0)).0);
    assert!(from > 500.0, "the elevation's line starts before it: {from}");
    let region = json!([[from - 100.0, 400], [to + 100.0, 1600]]);
    let detail = first(&run(&mut s, "detail_view", json!({"parent": e, "region": region, "scale": 20, "name": "Crust"})));
    let printed = sheet::draw_view(&s.model, detail, 20.0).unwrap();
    let (a, b) = extent(&printed);
    assert!((b - a - 1000.0 / 20.0 * sheet::DENSITY as f32).abs() < 1.0, "a metre of it: {a} to {b}");
    let middle = printed.view.width as f32 / 2.0;
    assert!(((a + b) / 2.0 - middle).abs() < 1.0, "in the middle of its frame: {a} to {b} in {}", printed.view.width);
    // Its legend, placed by default, at its region's top left.
    legend(&mut s, json!(detail), json!(true));
    let printed = sheet::draw_view(&s.model, detail, 20.0).unwrap();
    let ((x, y), _) = legends(&printed, None)[0];
    let (left, top) = sheet::framing(&s.model, detail, 20.0).unwrap().px(P2(0.0, 1600.0));
    assert!((x - left).abs() < 1.0 && (y - top).abs() < 1.0, "its legend at ({x}, {y}), its region at ({left}, {top})");
}

#[test]
fn an_elevations_image_carries_its_name() {
    let (s, e) = surveyed();
    let view = render::section_fit(&s.model, e, 800, 600);
    let png = tiny_skia::Pixmap::decode_png(&render::section_png(&s.model, e, view).unwrap()).unwrap();
    let name = s.model.view_name(e).unwrap();
    let across = 24..24 + crate::font::width(name, 16.0) as u32;
    let ink = across.flat_map(|x| (560..590).map(move |y| (x, y))).filter(|&(x, y)| png.pixel(x, y).unwrap().red() < 128).count();
    assert!(ink > 20, "{name}, at its bottom left: {ink} dark pixels");
}
