//! Survey areas in sections and elevations hidden by what stands in front of their face (`survey_area/seen.rs`,
//! `render/survey.rs`): as the face's own lines are, wholly or clipped to what is left, by another wall, a column, what the
//! line cuts, on a curved or a shaped face; never by what lies behind or beside it; the legend as it was; on paper, in SVG
//! and PDF, as on the screen.

use serde_json::{Value, json};

use crate::decay::Decay;
use crate::engine::Session;
use crate::geom::{self, P2};
use crate::model::{Element, Id};
use crate::render::{self, Drawing, Part, Prim, Rgb};
use crate::survey_area::{Frame, Seen};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn first(v: &Value) -> Id {
    v["ids"].get(0).or(Some(&v["id"])).and_then(Value::as_u64).unwrap()
}

fn area_of(s: &Session, id: Id) -> &crate::survey_area::SurveyArea {
    match s.model.elements.get(id) {
        Some(Element::SurveyArea(a)) => a,
        other => panic!("{id} is no survey area: {other:?}"),
    }
}

/// A wall 6 m long and 3 m tall, its exterior at y = 100, with a metre square area of crust on it from 1 m along and 0.5 m
/// up, and an elevation looking at it from y = 3000.
fn wall_with_area() -> (Session, Id, Id, Id) {
    let mut s = piers();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    let a = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[1000, 500], [2000, 500], [2000, 1500], [1000, 1500]], "condition": "crust"}),
    ));
    let e = first(&run(&mut s, "elevation", json!({"on": w, "at": [3000, 3000]})));
    (s, w, a, e)
}

/// A project with a square column type 400 a side, "Pier 400".
fn piers() -> Session {
    let mut s = Session::new();
    run(&mut s, "type", json!({"category": "column", "name": "Pier 400", "width": 400, "depth": 400}));
    s
}

/// Where area `a` lies in plan along the wall: its lowest and highest x, from its 3D decal.
fn x_range(s: &Session, a: Id) -> (f64, f64) {
    s.model.survey_decal(area_of(s, a)).iter().flatten().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p[0]), hi.max(p[0])))
}

fn fit(s: &Session, view: Id) -> render::View {
    render::section_fit(&s.model, view, 1200, 800)
}

fn drawing(s: &Session, view: Id) -> Drawing {
    render::section(&s.model, view, fit(s, view))
}

/// How much of drawing `d` element `id` fills, mm² of the drawing's own.
fn filled(d: &Drawing, id: Id) -> f64 {
    let mut total = 0.0;
    for (p, o) in d.prims.iter().zip(&d.owners) {
        if let (Prim::Fill { rings, .. }, Some(owner)) = (p, o)
            && *owner == id
        {
            for r in rings {
                let mm: Vec<P2> = r.iter().map(|q| d.view.mm(*q)).collect();
                total += geom::area(&mm);
            }
        }
    }
    total.abs()
}

/// The lines element `id` strokes in drawing `d`, in the drawing's own mm, each with whether it is closed.
fn strokes(d: &Drawing, id: Id) -> Vec<(Vec<P2>, bool)> {
    d.prims
        .iter()
        .zip(&d.owners)
        .filter(|(_, o)| **o == Some(id))
        .filter_map(|(p, _)| match p {
            Prim::Line { pts, closed, .. } => Some((pts.iter().map(|q| d.view.mm(*q)).collect(), *closed)),
            _ => None,
        })
        .collect()
}

/// What view `view` sees of area `a` past what may hide it there.
fn seen(s: &Session, view: Id, a: Id) -> Option<Seen> {
    let v = s.model.section_geometry(view).unwrap();
    let hiding = render::survey_hiding(&s.model, view, fit(s, view));
    s.model.survey_seen(area_of(s, a), &v, &hiding)
}

/// [`seen`] as it is with nothing in front of it: its rings as they are.
fn unhidden(s: &Session, view: Id, a: Id) -> Seen {
    let v = s.model.section_geometry(view).unwrap();
    let rings = s.model.survey_in_section(area_of(s, a), &v);
    Seen { lines: rings.iter().map(|r| (r.clone(), true)).collect(), fill: rings }
}

fn fill_area(got: &Seen) -> f64 {
    got.fill.iter().map(|r| geom::area(r)).sum::<f64>().abs()
}

/// No stretch of `seen`'s outline runs over the view's `s0` to `s1` (along its line) between heights `z0` and `z1`: the
/// box something in front of it covers.
fn no_line_over(got: &Seen, (s0, s1): (f64, f64), (z0, z1): (f64, f64)) {
    let (s0, s1) = (s0.min(s1), s0.max(s1));
    for (line, closed) in &got.lines {
        let n = line.len();
        for k in 0..if *closed { n } else { n - 1 } {
            let mid = (line[k] + line[(k + 1) % n]) * 0.5;
            let over = mid.0 > s0 + 1e-3 && mid.0 < s1 - 1e-3 && mid.1 > z0 + 1e-3 && mid.1 < z1 - 1e-3;
            assert!(!over, "a line at {mid:?} runs over what hides it ({s0}..{s1}, {z0}..{z1}): {line:?}");
        }
    }
}

#[test]
fn a_wall_in_front_hides_a_survey_area_wholly() {
    let (mut s, _, a, e) = wall_with_area();
    assert!((filled(&drawing(&s, e), a) - 1e6).abs() < 1e3, "drawn whole with nothing in front");
    assert_eq!(seen(&s, e, a).unwrap(), unhidden(&s, e, a), "its host's own faces hide nothing of it");
    run(&mut s, "wall", json!({"points": [[-500, 1500], [6500, 1500]], "height": 3000}));
    let d = drawing(&s, e);
    assert!(!d.owners.contains(&Some(a)), "nothing of it is drawn");
    let got = seen(&s, e, a).expect("the view still looks at its face");
    assert!(got.fill.is_empty() && got.lines.is_empty(), "{got:?}");
    // A lower wall in front hides what is under its top only.
    run(&mut s, "undo", json!({}));
    run(&mut s, "wall", json!({"points": [[-500, 1500], [6500, 1500]], "height": 1000}));
    let left = filled(&drawing(&s, e), a);
    assert!((left - 5e5).abs() < 1e3, "the top half shows over the low wall: {left}");
}

#[test]
fn a_column_in_front_of_part_of_an_area_clips_it_to_what_is_seen() {
    let (mut s, _, a, e) = wall_with_area();
    let (lo, _) = x_range(&s, a);
    // A pier 400 wide, its back 300 off the face, over x = lo + 100 to lo + 500.
    run(&mut s, "column", json!({"at": [lo + 300.0, 600], "type": "Pier 400", "height": 3000}));
    let d = drawing(&s, e);
    let left = filled(&d, a);
    assert!((left - 6e5).abs() < 2e3, "{left}");
    // Its outline stops where the pier stands: open lines, none over it.
    let lines = strokes(&d, a);
    assert!(!lines.is_empty() && lines.iter().all(|(_, closed)| !closed), "{lines:?}");
    let got = seen(&s, e, a).unwrap();
    assert!((fill_area(&got) - 6e5).abs() < 1.0, "exact in the model: {}", fill_area(&got));
    // Every piece wound as the outline is, so the non-zero rule fills each once.
    assert!(got.fill.iter().all(|r| geom::area(r) < 0.0));
    let frame = Frame::of(&s.model.section_geometry(e).unwrap());
    let pier = (frame.seen([lo + 100.0, 0.0, 0.0]).0, frame.seen([lo + 500.0, 0.0, 0.0]).0);
    no_line_over(&got, pier, (0.0, 3000.0));
    // Each end of the outline either side of the pier stops at its edge.
    let ends: Vec<f64> = got.lines.iter().flat_map(|(l, _)| [l[0].0, l[l.len() - 1].0]).collect();
    assert!(ends.iter().all(|x| (x - pier.0).abs() < 1e-6 || (x - pier.1).abs() < 1e-6), "{ends:?} vs {pier:?}");
    // Fully over it, a pier the area's width hides it all.
    run(&mut s, "undo", json!({}));
    run(&mut s, "type", json!({"category": "column", "name": "Pier 1400", "width": 1400, "depth": 400}));
    run(&mut s, "column", json!({"at": [lo + 500.0, 600], "type": "Pier 1400", "height": 3000}));
    assert_eq!(filled(&drawing(&s, e), a), 0.0);
}

#[test]
fn what_the_line_cuts_in_front_of_a_face_hides_it_past_the_line() {
    let (mut s, _, a, _) = wall_with_area();
    // A section along y = 3000 looking toward the wall's exterior (to -y).
    let sec = first(&run(&mut s, "section", json!({"start": [6500, 3000], "end": [-500, 3000]})));
    assert!((filled(&drawing(&s, sec), a) - 1e6).abs() < 1e3, "seen whole");
    let (lo, _) = x_range(&s, a);
    // A pier the line cuts through its middle: what lies past the line, 200 of it, stands in front of the area.
    let c = first(&run(&mut s, "column", json!({"at": [lo + 300.0, 3000], "type": "Pier 400", "height": 3000})));
    let d = drawing(&s, sec);
    assert!(d.owners.iter().zip(&d.parts).any(|(o, p)| *o == Some(c) && *p == Part::Cut), "the line cuts the pier");
    let left = filled(&d, a);
    assert!((left - 6e5).abs() < 2e3, "hidden behind the cut: {left}");
    let got = seen(&s, sec, a).unwrap();
    assert!((fill_area(&got) - 6e5).abs() < 1.0, "{}", fill_area(&got));
    let frame = Frame::of(&s.model.section_geometry(sec).unwrap());
    no_line_over(&got, (frame.seen([lo + 100.0, 0.0, 0.0]).0, frame.seen([lo + 500.0, 0.0, 0.0]).0), (0.0, 3000.0));
    // What lies before the line hides nothing: the line moved past the pier, nothing of it is left to.
    run(&mut s, "undo", json!({}));
    run(&mut s, "column", json!({"at": [lo + 300.0, 3500], "type": "Pier 400", "height": 3000}));
    assert_eq!(seen(&s, sec, a).unwrap(), unhidden(&s, sec, a));
}

#[test]
fn what_stands_behind_or_beside_a_face_hides_nothing_of_it() {
    let (mut s, _, a, e) = wall_with_area();
    let (lo, hi) = x_range(&s, a);
    let before = unhidden(&s, e, a);
    // Behind the wall, over the area as the view sees it.
    run(&mut s, "column", json!({"at": [lo + 300.0, -1000], "type": "Pier 400", "height": 3000}));
    // Beside it, in front of the wall.
    run(&mut s, "column", json!({"at": [hi + 500.0, 600], "type": "Pier 400", "height": 3000}));
    // Against the face, its back on it, beside the area too.
    run(&mut s, "column", json!({"at": [lo - 500.0, 300], "type": "Pier 400", "height": 3000}));
    // A wall behind, parallel.
    run(&mut s, "wall", json!({"points": [[-500, -2000], [6500, -2000]], "height": 3000}));
    // Low in front: under the area's bottom.
    run(&mut s, "wall", json!({"points": [[-500, 1500], [6500, 1500]], "height": 400}));
    assert_eq!(seen(&s, e, a).unwrap(), before);
    let d = drawing(&s, e);
    assert!((filled(&d, a) - 1e6).abs() < 1e3);
    assert!(strokes(&d, a).iter().all(|(_, closed)| *closed));
}

/// A section square to `chart`'s face at `uv`, `away` mm out from it and looking at it, and where on the face that is and
/// which way it faces.
fn section_facing(s: &mut Session, chart: &crate::face::Chart, uv: P2, away: f64) -> (Id, [f64; 3], [f64; 3]) {
    let (p, n) = (chart.point(uv), chart.normal(uv));
    let c = P2(p[0] + n[0] * away, p[1] + n[1] * away);
    // Looking along -n: the line runs so its left is -n.
    let d = P2(-n[1], n[0]);
    let (start, end) = (c - d * 5000.0, c + d * 5000.0);
    let sec = first(&run(s, "section", json!({"start": [start.0, start.1], "end": [end.0, end.1]})));
    (sec, p, n)
}

#[test]
fn a_column_in_front_of_a_curved_walls_area_hides_its_part() {
    let mut s = piers();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "arc": 120, "height": 3000})));
    let a = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[500, 500], [4500, 500], [4500, 1500], [500, 1500]]}),
    ));
    let chart = s.model.face_chart(area_of(&s, a).host, area_of(&s, a).face).unwrap();
    let (sec, p, n) = section_facing(&mut s, &chart, P2(2500.0, 1000.0), 3000.0);
    let whole = unhidden(&s, sec, a);
    assert!(fill_area(&whole) > 3e6, "{}", fill_area(&whole));
    // Its own curved face, chords and all, hides nothing of it.
    assert_eq!(seen(&s, sec, a).unwrap(), whole);
    // A square pier 800 out from the face's middle, wider as the view sees it turned.
    run(&mut s, "column", json!({"at": [p[0] + n[0] * 800.0, p[1] + n[1] * 800.0], "type": "Pier 400", "height": 3000}));
    let wide = 400.0 * (n[0].abs() + n[1].abs());
    let got = seen(&s, sec, a).unwrap();
    let expected = fill_area(&whole) - wide * 1000.0;
    assert!((fill_area(&got) - expected).abs() < 0.002 * expected, "{} vs {expected}", fill_area(&got));
    let frame = Frame::of(&s.model.section_geometry(sec).unwrap());
    let mid = frame.seen([p[0] + n[0] * 800.0, p[1] + n[1] * 800.0, 0.0]).0;
    no_line_over(&got, (mid - wide / 2.0, mid + wide / 2.0), (0.0, 3000.0));
    assert!((filled(&drawing(&s, sec), a) - expected).abs() < 0.005 * expected);
}

#[test]
fn a_column_in_front_of_a_shaped_face_hides_its_part_faceted_or_smooth() {
    let mut s = piers();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000})));
    run(&mut s, "add_wall_face_point", json!({"id": w, "face": "exterior", "at": [2000, 1500], "z": 300}));
    let a = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[1000, 500], [3000, 500], [3000, 2500], [1000, 2500]]}),
    ));
    let e = first(&run(&mut s, "elevation", json!({"on": w, "at": [2000, 4000]})));
    for smooth in [false, true] {
        if smooth {
            run(&mut s, "edit_wall_face_shape", json!({"id": w, "face": "exterior", "smooth": true}));
        }
        let whole = unhidden(&s, e, a);
        assert!((fill_area(&whole) - 4e6).abs() < 1.0, "smooth={smooth}: {}", fill_area(&whole));
        assert_eq!(seen(&s, e, a).unwrap(), whole, "smooth={smooth}: the bulge hides nothing of its own face square on");
        let (lo, _) = x_range(&s, a);
        // A pier in front of the bulge (300 at most), over x = lo + 600 to lo + 1000.
        let c = first(&run(&mut s, "column", json!({"at": [lo + 800.0, 1200], "type": "Pier 400", "height": 3000})));
        let got = seen(&s, e, a).unwrap();
        assert!((fill_area(&got) - (4e6 - 400.0 * 2000.0)).abs() < 1.0, "smooth={smooth}: {}", fill_area(&got));
        let frame = Frame::of(&s.model.section_geometry(e).unwrap());
        no_line_over(&got, (frame.seen([lo + 600.0, 0.0, 0.0]).0, frame.seen([lo + 1000.0, 0.0, 0.0]).0), (0.0, 3000.0));
        run(&mut s, "delete", json!({"ids": [c]}));
    }
}

#[test]
fn a_survey_area_hidden_keeps_its_row_in_the_colour_fill_legend() {
    let (mut s, _, a, e) = wall_with_area();
    let rows = |s: &mut Session| run(s, "colour_fill", json!({"view": e, "by": "condition", "legend": [0, 2800]}))["rows"].clone();
    let shown = rows(&mut s);
    let swatches = |s: &Session| -> Vec<Rgb> {
        let d = drawing(s, e);
        d.prims
            .iter()
            .zip(&d.owners)
            .filter(|(_, o)| o.is_none())
            .filter_map(|(p, _)| match p {
                Prim::Fill { color, .. } => Some(*color),
                _ => None,
            })
            .collect()
    };
    let before = swatches(&s);
    let [r, g, b] = Decay::Crust.colour().unwrap();
    assert!(before.contains(&Rgb(r, g, b)));
    run(&mut s, "wall", json!({"points": [[-500, 1500], [6500, 1500]], "height": 3000}));
    assert!(!drawing(&s, e).owners.contains(&Some(a)), "hidden");
    assert_eq!(rows(&mut s), shown, "the same rows");
    assert_eq!(swatches(&s), before, "the same legend drawn");
    assert!(crate::commands::colour_fill::drawn(&s.model, e, "surveyarea").contains(&a));
}

#[test]
fn paper_svg_and_pdf_hide_a_survey_area_as_the_screen_does() {
    let (mut s, _, a, e) = wall_with_area();
    run(&mut s, "colour_fill", json!({"view": e, "by": "condition"}));
    let [r, g, b] = Decay::Crust.colour().unwrap();
    let hex = format!("#{r:02x}{g:02x}{b:02x}");
    let scale = 50.0;
    let paper = |s: &Session| crate::sheet::draw_view(&s.model, e, scale).expect("the elevation goes on paper");
    let whole = paper(&s);
    assert!((filled(&whole, a) - 1e6 / (scale * scale)).abs() < 1.0, "{}", filled(&whole, a));
    assert!(render::svg(&whole).to_lowercase().contains(&hex), "the SVG fills it");
    let (lo, _) = x_range(&s, a);
    run(&mut s, "column", json!({"at": [lo + 300.0, 600], "type": "Pier 400", "height": 3000}));
    let screen = filled(&drawing(&s, e), a);
    let part = paper(&s);
    let on_paper = filled(&part, a) * scale * scale;
    assert!((on_paper - screen).abs() < 0.005 * screen, "paper {on_paper} vs screen {screen}");
    assert!((on_paper - 6e5).abs() < 3e3, "{on_paper}");
    assert!(strokes(&part, a).iter().all(|(_, closed)| !closed), "its outline cut on paper too");
    let mm = |px: u32| f64::from(px) / crate::sheet::DENSITY;
    let pdf = crate::pdf::pdf(&[(&part, P2(mm(part.view.width), mm(part.view.height)))]);
    assert!(pdf.starts_with(b"%PDF"), "a PDF of it");
    // Wholly hidden: on paper, in SVG and in the PDF's drawing, nothing of it.
    run(&mut s, "undo", json!({}));
    run(&mut s, "wall", json!({"points": [[-500, 1500], [6500, 1500]], "height": 3000}));
    let hidden = paper(&s);
    assert_eq!(filled(&hidden, a), 0.0);
    assert!(!hidden.owners.contains(&Some(a)));
    assert!(!render::svg(&hidden).to_lowercase().contains(&hex), "the SVG doesn't fill it");
}
