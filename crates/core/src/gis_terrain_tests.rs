//! Terrain from map files: an elevation grid (`gis/grid.rs`), a map drawing's points and contours, and a survey by its map
//! coordinates, each at its place and height on the site. The sites and the ground are invented: round numbers on the map's
//! grid and heights worked out from a formula, so a test knows what each cell should be.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::geom::{self, P2};
use crate::gis_tests::{collection, fails, feature, notes, placed, run, write};
use crate::model::{Element, MAX_TOPO_POINTS, ShapePoint, SplitLine, Toposolid};

pub(crate) const EAST: f64 = 500_000.0;
pub(crate) const NORTH: f64 = 4_982_950.0;
/// How high the site's zero is, metres.
pub(crate) const HIGH: f64 = 120.0;

/// A project 120 m up, its x axis turned `rotation` degrees from the map's east.
pub(crate) fn high(rotation: f64) -> Session {
    placed(json!({"crs": "EPSG:7791", "eastings": EAST * 1e3, "northings": NORTH * 1e3, "height": HIGH * 1e3, "rotation": rotation}))
}

/// A tilted plane, metres above the map's zero, `x` east and `y` north of the site.
pub(crate) fn plane(x: f64, y: f64) -> f64 {
    118.0 + 0.1 * x + 0.05 * y
}

/// An ESRI ASCII grid of `cols` by `rows` cells of `cell` metres, the middle of its lower left one `x`, `y` from the site: each
/// cell's height, none for a cell without. `more` is what its header has besides.
pub(crate) fn asc((cols, rows): (usize, usize), (x, y): (f64, f64), cell: f64, more: &str, z: impl Fn(f64, f64) -> Option<f64>) -> String {
    let mut text = format!("ncols {cols}\nnrows {rows}\nxllcenter {:.3}\nyllcenter {:.3}\ncellsize {cell}\n{more}", EAST + x, NORTH + y);
    for r in (0..rows).rev() {
        for c in 0..cols {
            match z(x + c as f64 * cell, y + r as f64 * cell) {
                Some(z) => text += &format!("{z:.3} "),
                None => text += "-9999 ",
            }
        }
        text.push('\n');
    }
    text
}

/// The parameters of a grid given as text, in the project's system.
fn text(grid: &str) -> Value {
    json!({"text": grid, "crs": 7791})
}

pub(crate) fn with(mut p: Value, more: Value) -> Value {
    p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    p
}

pub(crate) fn ground<'s>(s: &'s Session, r: &Value) -> &'s Toposolid {
    match s.model.elements.get(r["id"].as_u64().unwrap()) {
        Some(Element::Toposolid(t)) => t,
        e => panic!("{e:?}"),
    }
}

/// The ground's height, metres on the map, `x` east and `y` north of the site; none where there is none.
pub(crate) fn height(s: &mut Session, r: &Value, x: f64, y: f64) -> Option<f64> {
    let [a, b, _] = s.model.site().to_internal([(EAST + x) * 1e3, (NORTH + y) * 1e3, 0.0]);
    run(s, "ground_at", json!({"at": [a, b], "id": r["id"]}))["points"][0]["z"].as_f64().map(|z| z / 1e3 + HIGH)
}

pub(crate) fn near(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-4)
}

/// The ground's own top, made by nothing of the reader: how many of `cells` (metres from the site, and height) stand on it, and
/// the furthest one is off it, mm.
fn off(s: &Session, r: &Value, cells: impl Iterator<Item = (f64, f64, f64)>) -> (usize, f64) {
    let faces = s.model.toposolid_faces(ground(s, r));
    let bin = |v: f64| (v / 40_000.0).floor() as i64;
    let mut bins: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
    for (i, (ring, _)) in faces.iter().enumerate() {
        let [x0, y0, x1, y1] = geom::ring_box(ring, 1.0);
        for x in bin(x0)..=bin(x1) {
            for y in bin(y0)..=bin(y1) {
                bins.entry((x, y)).or_default().push(i);
            }
        }
    }
    let (mut on, mut most) = (0, 0f64);
    for (x, y, z) in cells {
        let [a, b, z] = s.model.site().to_internal([(EAST + x) * 1e3, (NORTH + y) * 1e3, z * 1e3]);
        let q = P2(a, b);
        let under = |i: &&usize| {
            geom::contains(&faces[**i].0, q) || geom::ring_edges(&faces[**i].0).any(|(a, b)| geom::dist_to_segment(q, a, b) < 0.01)
        };
        if let Some(i) = bins.get(&(bin(a), bin(b))).into_iter().flatten().find(under) {
            on += 1;
            most = most.max((faces[*i].1.at(q) - z).abs());
        }
    }
    (on, most)
}

// ---------- drawings and points files ----------

#[test]
fn a_map_s_heights_have_the_site_s_taken_off_as_a_points_file_s_have() {
    for rotation in [0.0, 30.0] {
        let mut s = high(rotation);
        let spots: Vec<(f64, f64)> = (0..4).flat_map(|i| (0..4).map(move |j| (f64::from(i) * 5.0, f64::from(j) * 5.0))).collect();
        let marks = spots.iter().map(|&(x, y)| feature(json!({}), "Point", json!([EAST + x, NORTH + y, plane(x, y)]))).collect();
        let map = run(&mut s, "import_cad", json!({"path": write("terrain", "spots.geojson", collection(Some("EPSG:7791"), marks))}));
        let drawn = run(&mut s, "toposolid_import", json!({"import": map["id"]}));
        assert_eq!(drawn["top"], json!([-2000.0, 250.0]), "{drawn}");
        let csv: String = spots.iter().map(|&(x, y)| format!("{},{},{}\n", EAST + x, NORTH + y, plane(x, y))).collect();
        let survey = run(&mut s, "toposolid_import", json!({"text": csv, "position": "shared"}));
        assert_eq!(drawn["top"], survey["top"], "{survey}");
        for (x, y) in [(0.0, 0.0), (7.0, 3.0), (15.0, 15.0)] {
            let (a, b) = (height(&mut s, &drawn, x, y), height(&mut s, &survey, x, y));
            assert!(near(a, plane(x, y)) && near(b, plane(x, y)), "{rotation}: {a:?} {b:?}");
        }
        for r in [&drawn, &survey] {
            assert_eq!(r["heights"], "as in the file; reference unverified", "{r}");
        }
        // Contours, lines with a height, the same.
        let line = |y: f64, z: f64| feature(json!({}), "LineString", json!([[EAST, NORTH + y, z], [EAST + 20.0, NORTH + y, z]]));
        let lines = collection(Some("EPSG:7791"), vec![line(0.0, 119.0), line(10.0, 120.5)]);
        let map = run(&mut s, "import_cad", json!({"path": write("terrain", "lines.geojson", lines)}));
        assert_eq!(run(&mut s, "toposolid_import", json!({"import": map["id"]}))["top"], json!([-1000.0, 500.0]));
    }
}

#[test]
fn a_drawing_that_is_no_map_keeps_the_heights_it_is_drawn_at() {
    let mut s = high(0.0);
    let path = crate::cad_tests::file("terrain", "survey.dxf", &crate::cad_tests::survey(true));
    let cad = run(&mut s, "import_cad", json!({"path": path}));
    let r = run(&mut s, "toposolid_import", json!({"import": cad["id"]}));
    assert_eq!((&r["top"], r.get("heights")), (&json!([2_881_000.0, 2_885_000.0]), None), "{r}");
}

#[test]
fn a_survey_on_a_national_grid_lands_by_shared_coordinates() {
    for rotation in [0.0, -17.5] {
        let mut s = high(rotation);
        let csv: String = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0), (7.123, 4.567)]
            .iter()
            .map(|(x, y)| format!("{:.3},{:.3},{:.6}\n", EAST + x, NORTH + y, plane(*x, *y)))
            .collect();
        let r = run(&mut s, "toposolid_import", json!({"text": csv, "position": "shared"}));
        assert_eq!((&r["area_m2"], &r["top"]), (&json!(400.0), &json!([-2000.0, 1000.0])), "{r}");
        // To a hundredth of a millimetre, five thousand kilometres from the grid's zero.
        let at = s.model.site().to_internal([(EAST + 7.123) * 1e3, (NORTH + 4.567) * 1e3, plane(7.123, 4.567) * 1e3]);
        let p = ground(&s, &r).shape.points.iter().find(|p| p.at.dist(P2(at[0], at[1])) < 0.01).unwrap();
        assert!((p.z - at[2]).abs() < 0.01, "{} {}", p.z, at[2]);
        // Acquired by a project placed nowhere, it lands on the origin.
        let mut new = Session::new();
        let r = run(&mut new, "toposolid_import", json!({"text": csv, "position": "shared", "acquire": true}));
        assert_eq!(r["top"], json!([0.0, 3000.0]), "{r}");
        // Its numbers as the project's are past what a model reaches; by its middle it is moved as any survey is.
        let e = fails(&mut s, "toposolid_import", json!({"text": csv, "position": "origin"}));
        assert!(e.contains("past the 1000000000 mm a model reaches"), "{e}");
        let r = run(&mut s, "toposolid_import", json!({"text": csv}));
        assert_eq!((&r["top"], r.get("heights")), (&json!([0.0, 3000.0]), None), "{r}");
    }
    // What is on no map, or lands nowhere near, is refused.
    let mut s = high(0.0);
    let e = fails(&mut s, "toposolid_import", json!({"text": "0,0,0\n1e12,0,0\n0,9,0\n", "position": "shared"}));
    assert!(e.contains("line 2"), "{e}");
    // One coordinate mistyped, placed by its middle: how far it runs, not advice to do what was done.
    let e = fails(&mut s, "toposolid_import", json!({"text": "0,0,0\n1e10,0,0\n0,9,0\n5,5,1\n"}));
    assert!(e.contains("from 0 to 10000000000000 in x, from 0 to 9000 in y") && e.contains("mistyped"), "{e}");
    assert!(!e.contains("`position`: center"), "{e}");
    let e = fails(&mut s, "toposolid_import", json!({"text": "0,0,0\n9,0,0\n0,9,0\n", "at": [999_999_999.0, 0]}));
    assert!(e.contains("`at`") && !e.contains("mistyped"), "{e}");
    let e = fails(&mut s, "toposolid_import", json!({"text": "0,0,0\n9,0,0\n0,9,0\n", "position": "shared"}));
    assert!(e.contains("a model reaches"), "{e}");
}

// ---------- where a grid lands ----------

#[test]
fn a_grid_of_a_tilted_plane_is_the_plane_on_a_turned_site_too() {
    for (rotation, scale) in [(0.0, 1.0), (30.0, 1.0), (-112.5, 0.9996)] {
        let mut s = high(rotation);
        run(&mut s, "georeference", json!({"scale": scale}));
        let path = write("terrain", "plane.asc", asc((5, 5), (0.0, 0.0), 5.0, "", |x, y| Some(plane(x, y))));
        let r = run(&mut s, "toposolid_import", json!({"file": path, "crs": "EPSG:7791", "name": "Ground"}));
        for (x, y) in [(0.0, 0.0), (20.0, 0.0), (0.0, 20.0), (20.0, 20.0), (7.0, 3.0), (13.3, 18.1)] {
            let z = height(&mut s, &r, x, y);
            assert!(near(z, plane(x, y)), "{rotation} {x} {y}: {z:?}");
        }
        assert_eq!(height(&mut s, &r, 20.5, 10.0), None);
        assert_eq!((&r["points"], &r["top"]), (&json!(25), &json!([-2000.0, 1000.0])), "{r}");
        assert!((r["area_m2"].as_f64().unwrap() - 400.0 / (scale * scale)).abs() < 0.01, "{r}");
        assert_eq!(r["heights"], "as in the file; reference unverified");
        let g = &r["grid"];
        assert_eq!(
            (&g["file_crs"]["code"], &g["site_crs"]["code"], &g["step"], &g["cells"]),
            (&json!(7791), &json!(7791), &json!(1), &json!(25))
        );
        assert_eq!((&g["columns"], &g["rows"], &g["holes"], &g["largest_error"]), (&json!(5), &json!(5), &json!(0), &json!(0.0)), "{r}");
        // Hosted on a level that isn't the lowest it stands where it did, and one undo takes it back.
        let up = run(&mut s, "toposolid_import", json!({"file": path, "crs": 7791, "level": "Level 2"}));
        assert_eq!(up["top"], r["top"]);
        run(&mut s, "undo", json!({}));
        assert!(s.model.elements.get(up["id"].as_u64().unwrap()).is_none());
    }
}

#[test]
fn corner_and_centre_origins_differ_by_half_a_cell() {
    let mut s = high(0.0);
    let centre = asc((5, 5), (0.0, 0.0), 10.0, "", |x, y| Some(plane(x, y)));
    let corner = centre.replace("xllcenter", "XLLCORNER").replace("yllcenter", "YLLCORNER");
    let mixed = centre.replace("xllcenter", "xllcorner");
    let corner_of = |s: &mut Session, grid: &str| {
        let r = run(s, "toposolid_import", text(grid));
        let b = geom::ring_box(&ground(s, &r).boundary, 0.0);
        [b[0], b[1]].map(|v| (v * 100.0).round() / 100.0)
    };
    assert_eq!(corner_of(&mut s, &centre), [0.0, 0.0]);
    assert_eq!(corner_of(&mut s, &corner), [5000.0, 5000.0]);
    assert_eq!(corner_of(&mut s, &mixed), [5000.0, 0.0]);
    // The same numbers on one line, or by other line ends and in capitals, are the same grid.
    let flat = centre.replace('\n', "\r\n").to_uppercase();
    assert_eq!(corner_of(&mut s, &flat), [0.0, 0.0]);
}

#[test]
fn a_number_in_the_header_is_read_whole_however_long_it_is() {
    let mut s = high(0.0);
    let grid = asc((5, 5), (0.0, 0.0), 10.0, "", |x, y| Some(plane(x, y)));
    let long = grid.replace("cellsize 10", "cellsize 1.0000000000000000000000000e+01");
    let r = run(&mut s, "toposolid_import", text(&long));
    assert_eq!((&r["grid"]["cell"], &r["area_m2"]), (&json!(10_000.0), &json!(1600.0)), "{r}");
    // Past what a number is written with it is refused, never cut to another one.
    for digits in [61, 100_000] {
        let e = fails(&mut s, "toposolid_import", text(&grid.replace("cellsize 10", &format!("cellsize 10.{}1", "0".repeat(digits)))));
        assert!(e.contains("`cellsize`") && e.contains("64 characters") && e.len() < 700, "{}", e.chars().take(700).collect::<String>());
    }
    // A mark the header doesn't give is told whole, to be put there as it is.
    let mark = "-3.4028234663852885981e+38";
    let e = fails(&mut s, "toposolid_import", text(&grid.replacen("118.000", mark, 1)));
    assert!(e.contains(&format!("`NODATA_value {mark}`")), "{e}");
}

// ---------- cells without a height ----------

#[test]
fn a_cell_without_a_height_is_a_hole_never_a_pit() {
    let gap = |x: f64, y: f64| (!(x == 20.0 && y == 20.0)).then(|| plane(x, y));
    let named = asc((9, 9), (0.0, 0.0), 5.0, "NODATA_value -9999\n", gap);
    // The format's own default when the header has no line for it, another number, and one written with fewer digits.
    let unsaid = asc((9, 9), (0.0, 0.0), 5.0, "", gap);
    let zero = named.replace("-9999", "0");
    let float = named.replace("NODATA_value -9999", "NODATA_value -3.4028234663852886e+38").replace("-9999", "-3.402823e+38");
    let marks = ["nan", "inf", "-1.797693134862316e+308", "-3.4028234663852885981e+38", "-3.40282346638528859811704183484516925e+38"];
    let marks = marks.map(|mark| named.replace("-9999", mark));
    let grids = [(&named, false), (&unsaid, true), (&zero, false), (&float, false)];
    for (grid, said) in grids.into_iter().chain(marks.iter().map(|grid| (grid, false))) {
        for rotation in [0.0, 30.0] {
            let mut s = high(rotation);
            let r = run(&mut s, "toposolid_import", text(grid));
            // The ground stops at the cells round it: there is none in between, and none of it is low.
            assert_eq!((height(&mut s, &r, 20.0, 20.0), height(&mut s, &r, 17.0, 23.0)), (None, None), "{r}");
            assert!(near(height(&mut s, &r, 15.0, 20.0), plane(15.0, 20.0)) && near(height(&mut s, &r, 14.0, 26.0), plane(14.0, 26.0)));
            assert_eq!((&r["top"], &r["area_m2"], &r["grid"]["holes"]), (&json!([-2000.0, 4000.0]), &json!(1500.0), &json!(1)), "{r}");
            let t = ground(&s, &r);
            assert!(t.openings.len() == 1 && t.shape.points.iter().all(|p| p.z > -2001.0), "{r}");
            assert_eq!(notes(&r).contains("-9999"), said, "{r}");
        }
    }
}

#[test]
fn holes_that_meet_reach_the_edge_or_part_the_ground_are_kept_as_ground_can_be() {
    let mut s = high(0.0);
    // Two that meet at a corner: one hole, since a hole may not touch itself or another.
    let meet = |x: f64, y: f64| (![(15.0, 15.0), (25.0, 25.0)].contains(&(x, y))).then(|| plane(x, y));
    let r = run(&mut s, "toposolid_import", text(&asc((9, 9), (0.0, 0.0), 5.0, "", meet)));
    assert_eq!(r["grid"]["holes"], 1, "{r}");
    assert!(height(&mut s, &r, 15.0, 15.0).is_none() && height(&mut s, &r, 25.0, 25.0).is_none());
    // One at the edge: the outline goes round it.
    let edge = |x: f64, y: f64| (!(x == 20.0 && y == 0.0)).then(|| plane(x, y));
    let r = run(&mut s, "toposolid_import", text(&asc((9, 9), (0.0, 0.0), 5.0, "", edge)));
    assert_eq!((&r["grid"]["holes"], &r["area_m2"]), (&json!(0), &json!(1550.0)), "{r}");
    // A river of them across: the larger bank is the ground, and the reply says what was left out.
    let river = |x: f64, y: f64| (x != 15.0).then(|| plane(x, y));
    let r = run(&mut s, "toposolid_import", text(&asc((9, 9), (0.0, 0.0), 5.0, "", river)));
    assert_eq!(r["area_m2"], 800.0, "{r}");
    assert!(notes(&r).contains("1 smaller piece") && notes(&r).contains("400 m²"), "{r}");
    // No four cells together with a height: no ground.
    let e = fails(&mut s, "toposolid_import", text(&asc((9, 9), (0.0, 0.0), 5.0, "", |x, y| (x == y).then_some(120.0))));
    assert!(e.contains("no ground"), "{e}");
}

#[test]
fn a_boundary_through_the_corner_of_a_hole_makes_a_bay_not_an_error() {
    let hole = asc((9, 9), (0.0, 0.0), 5.0, "", |x, y| (!(x == 20.0 && y == 20.0)).then(|| plane(x, y)));
    // One slants past the hole's corner at [25000, 25000], one has a corner of its own there. Each block of cells is 25 m².
    for off in [0.0, 0.7, 1.1] {
        // Past a millimetre from the hole, as a corner 1.1 mm further each way is, there is room for ground between.
        let (slant, far) = (10_000.0 + off, 25_000.0 + f64::min(off, 0.7));
        let slanted = json!([[0, 0], [40_000, 0], [40_000, slant], [slant, 40_000], [0, 40_000]]);
        let ell = json!([[0, 0], [40_000, 0], [40_000, far], [far, far], [far, 40_000], [0, 40_000]]);
        for (boundary, whole) in [(slanted, 1150.0), (ell, 1375.0)] {
            let mut s = high(0.0);
            let r = run(&mut s, "toposolid_import", with(text(&hole), json!({"boundary": boundary})));
            let area = r["area_m2"].as_f64().unwrap();
            assert!(area < whole - 100.0 && area > whole - 126.0, "{off}: {r}");
            assert_eq!((height(&mut s, &r, 20.0, 20.0), &r["grid"]["holes"]), (None, &json!(0)), "{r}");
            assert!(near(height(&mut s, &r, 7.0, 3.0), plane(7.0, 3.0)) && notes(&r).contains("no ground"), "{r}");
            // What the boundary leaves outside is no piece of ground.
            assert!(!notes(&r).contains("smaller piece"), "{r}");
        }
    }
    // Boundaries with corners at the cells' own places, over ground full of holes: ground or none, never an outline that touches itself.
    let mut seed = 7u64;
    let mut next = move |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let mut made = 0;
    for k in 0..150 {
        let mut s = high(if k % 2 == 0 { 0.0 } else { 76.5 });
        let gone: Vec<bool> = (0..196).map(|_| next(12) == 0).collect();
        let grid = asc((14, 14), (0.0, 0.0), 5.0, "", |x, y| (!gone[(x / 5.0) as usize * 14 + (y / 5.0) as usize]).then(|| plane(x, y)));
        let mut at = |x: u64, y: u64| {
            let (e, n) = (EAST + 5.0 * (x + next(6)) as f64, NORTH + 5.0 * (y + next(6)) as f64);
            let [a, b, _] = s.model.site().to_internal([e * 1e3, n * 1e3, 0.0]);
            [a, b]
        };
        let boundary = [at(0, 0), at(8, 0), at(8, 8), at(0, 8)];
        match s.execute("toposolid_import", &with(text(&grid), json!({"boundary": boundary}))) {
            Ok(r) => {
                made += 1;
                let most = geom::area(&boundary.map(|[x, y]| P2(x, y))).abs() / 1e6 + 0.1;
                assert!(r["area_m2"].as_f64().unwrap() <= most && r["grid"]["largest_error"].as_f64().unwrap() < 1.0, "{k}: {r}");
            }
            Err(e) => assert!(e.contains("no ground"), "{k}: {boundary:?} {e}"),
        }
    }
    assert!(made > 140, "{made}");
}

// ---------- clipped, thinned and simplified ----------

/// Ground that rolls, so no plane goes through it: metres.
fn rolling(x: f64, y: f64) -> f64 {
    125.0 + 4.0 * (x / 60.0).sin() * (y / 45.0).cos() + 0.02 * x
}

#[test]
fn nothing_remains_outside_the_clip() {
    let grid = asc((61, 61), (-10.0, -10.0), 1.0, "", |x, y| Some(rolling(x, y)));
    let clip = [P2(1500.0, 2250.0), P2(30_250.0, 5_000.0), P2(20_000.0, 18_000.0), P2(27_000.0, 33_333.0), P2(4_000.0, 28_000.0)];
    let mut s = high(20.0);
    let ring: Vec<[f64; 2]> = clip.iter().map(|p| [p.0, p.1]).collect();
    let plot = run(&mut s, "property_line", json!({"points": ring}));
    let guid = s.model.elements.guid(plot["id"].as_u64().unwrap()).unwrap();
    for boundary in [json!(ring), plot["id"].clone(), json!(guid)] {
        let r = run(&mut s, "toposolid_import", with(text(&grid), json!({"boundary": boundary})));
        let t = ground(&s, &r);
        let inside = |p: P2| geom::contains(&clip, p) || geom::ring_edges(&clip).any(|(a, b)| geom::dist_to_segment(p, a, b) < 0.01);
        assert!(t.boundary.iter().all(|p| inside(*p)) && t.shape.points.iter().all(|p| inside(p.at)), "{r}");
        assert!((r["area_m2"].as_f64().unwrap() - geom::area(&clip) / 1e6).abs() < 0.01, "{r}");
        // The heights along the cut are the grid's, not the level's or a guess: within what a metre's cell bends.
        for p in &t.shape.points {
            let [e, n, z] = s.model.site().to_shared([p.at.0, p.at.1, p.z]);
            assert!((z / 1e3 - rolling(e / 1e3 - EAST, n / 1e3 - NORTH)).abs() < 0.01, "{p:?}");
        }
    }
    // One that reaches past the grid: the ground is where both are, and the reply says so. One off it is refused, told where the grid is.
    let r = run(&mut s, "toposolid_import", with(text(&grid), json!({"boundary": [[0, 0], [200000, 0], [200000, 9000], [0, 9000]]})));
    assert!(notes(&r).contains("of the boundary") && notes(&r).contains("no ground"), "{r}");
    assert!(ground(&s, &r).boundary.iter().all(|p| (-1.0..=9001.0).contains(&p.1)));
    let e = fails(&mut s, "toposolid_import", with(text(&grid), json!({"boundary": [[2e6, 0], [3e6, 0], [3e6, 1e6]]})));
    assert!(e.contains("outside the grid"), "{e}");
    // A points file takes a property line too, and nothing else is one.
    let csv = "0,0,1\n40,0,1\n40,40,2\n0,40,2\n";
    let r = run(&mut s, "toposolid_import", json!({"text": csv, "position": "origin", "boundary": plot["id"]}));
    assert!((r["area_m2"].as_f64().unwrap() - geom::area(&clip) / 1e6).abs() < 0.01, "{r}");
    let e = fails(&mut s, "toposolid_import", with(text(&grid), json!({"boundary": r["id"]})));
    assert!(e.contains("property line"), "{e}");
}

#[test]
fn step_thins_and_says_how_far_off_that_is() {
    let grid = asc((41, 41), (0.0, 0.0), 1.0, "", |x, y| Some(rolling(x, y)));
    let cells = || {
        (0..41).flat_map(|i| (0..41).map(move |j| (f64::from(i), f64::from(j)))).map(|(x, y)| (x, y, (rolling(x, y) * 1e3).round() / 1e3))
    };
    let mut s = high(20.0);
    let mut said = Vec::new();
    for (step, points) in [(1, 1681), (7, 49), (400, 4)] {
        let r = run(&mut s, "toposolid_import", with(text(&grid), json!({"step": step})));
        assert_eq!((&r["points"], &r["grid"]["cells"], &r["area_m2"]), (&json!(points), &json!(1681), &json!(1600.0)), "{r}");
        let (on, most) = off(&s, &r, cells());
        let stated = r["grid"]["largest_error"].as_f64().unwrap();
        assert!(on == 1681 && (stated - most).abs() <= 0.011 && stated >= most - 1e-6, "{step}: {stated} {most}");
        said.push(stated);
    }
    assert!(said[0] == 0.0 && said[0] < said[1] && said[1] < said[2], "{said:?}");
    for step in [json!(0), json!(-1), json!(1.5), json!("2")] {
        let e = fails(&mut s, "toposolid_import", with(text(&grid), json!({"step": step})));
        assert!(e.contains("`step`"), "{e}");
    }
}

#[test]
fn a_large_grid_comes_under_the_cap_and_its_largest_error_is_true() {
    let n = 2000;
    let z = |c: usize, r: usize| {
        let (x, y) = (c as f64, r as f64);
        // A hill, and a mast of one cell no thinning would keep.
        let mast = if (c, r) == (1003, 997) { 12.0 } else { 0.0 };
        (rolling(x, y) + 30.0 * (x / 700.0).sin() * (y / 500.0).sin() + mast) * 100.0
    };
    let mut grid = format!("ncols {n}\nnrows {n}\nxllcenter {EAST}\nyllcenter {NORTH}\ncellsize 1\nNODATA_value -9999\n");
    for r in (0..n).rev() {
        for c in 0..n {
            grid += &format!("{:.2} ", z(c, r).round() / 100.0);
        }
        grid.push('\n');
    }
    let path = write("terrain", "large.asc", &grid);
    let mut s = high(10.0);
    let start = std::time::Instant::now();
    let r = run(&mut s, "toposolid_import", json!({"file": path, "crs": 7791}));
    let took = start.elapsed();
    let points = r["points"].as_u64().unwrap() as usize;
    assert!(points <= MAX_TOPO_POINTS && points > MAX_TOPO_POINTS / 2, "{r}");
    let cells = (0..n).flat_map(|c| (0..n).map(move |r| (c, r))).map(|(c, r)| (c as f64, r as f64, z(c, r).round() / 100.0));
    let (on, most) = off(&s, &r, cells);
    let stated = r["grid"]["largest_error"].as_f64().unwrap();
    assert!(on == n * n && r["grid"]["cells"] == n * n, "{on} {r}");
    assert!((stated - most).abs() <= 0.011 && stated >= most - 1e-6, "{stated} {most}");
    assert!(stated > 11_000.0 && notes(&r).contains("largest error"), "{r}");
    // Bounded: far inside what a person waits for, in a debug build too.
    assert!(took.as_secs() < 60, "{took:?}");
    // Clipped, a site of it keeps every cell.
    let r = run(
        &mut s,
        "toposolid_import",
        json!({"file": path, "crs": 7791, "boundary": [[400000, 400000], [480000, 400000], [480000, 500000], [400000, 500000]]}),
    );
    assert_eq!((&r["grid"]["step"], &r["area_m2"]), (&json!(1), &json!(8000.0)), "{r}");
    std::fs::remove_file(path).unwrap();
}

// ---------- its map system ----------

#[test]
fn a_grid_s_map_system_is_said_never_guessed() {
    let grid = asc((3, 3), (0.0, 0.0), 5.0, "", |x, y| Some(plane(x, y)));
    let mut s = high(0.0);
    // The file names none.
    let bare = write("terrain-crs", "bare.asc", &grid);
    for p in [json!({"file": bare}), json!({"text": grid})] {
        let e = fails(&mut s, "toposolid_import", p);
        assert!(e.contains("`crs`") && e.contains("what map system"), "{e}");
    }
    // A .prj beside it does, whatever its case; `crs` wins over it, and that is said.
    let beside = write("terrain-crs", "beside.asc", &grid);
    write("terrain-crs", "beside.PRJ", crate::crs::wkt(7791).unwrap());
    let r = run(&mut s, "toposolid_import", json!({"file": beside}));
    assert_eq!((&r["grid"]["file_crs"]["code"], r["notes"].as_array().unwrap().len()), (&json!(7791), 0), "{r}");
    let r = run(&mut s, "toposolid_import", json!({"file": beside, "crs": 25832}));
    assert!(notes(&r).contains("EPSG:7791") && notes(&r).contains("the `crs` given") && notes(&r).contains("nothing was corrected"), "{r}");
    // One that can't be told is asked for, and so is another system: nothing is converted, degrees neither.
    let odd = write("terrain-crs", "odd.asc", &grid);
    write("terrain-crs", "odd.prj", "Projection UTM\nZone 32\n");
    let e = fails(&mut s, "toposolid_import", json!({"file": odd}));
    assert!(e.contains(".prj") && e.contains("`crs`"), "{e}");
    assert!(notes(&run(&mut s, "toposolid_import", json!({"file": odd, "crs": 7791}))).contains(".prj"));
    for (code, words) in [
        (7792, "doesn't convert between them"),
        (4326, "longitude and latitude"),
        (4265, "longitude and latitude"),
        (999_999, "isn't a CRS"),
    ] {
        let e = fails(&mut s, "toposolid_import", with(text(&grid), json!({"crs": code})));
        assert!(e.contains(words), "{code}: {e}");
    }
    let e = fails(&mut s, "toposolid_import", with(text(&grid), json!({"crs": "Monte Mario"})));
    assert!(e.contains("`crs`"), "{e}");
    // Nor is there a place for it in a project without a map system, or on a grid that counts west and south.
    let e = fails(&mut Session::new(), "toposolid_import", text(&grid));
    assert!(e.contains("map system") && e.contains("location"), "{e}");
    let mut lo = placed(json!({"crs": "EPSG:2053"}));
    let e = fails(&mut lo, "toposolid_import", with(text(&grid), json!({"crs": 2053})));
    assert!(e.contains("counts west and south"), "{e}");
    // Far from the project: told how far.
    let mut far = placed(json!({"crs": "EPSG:7791", "eastings": 0.0, "northings": 0.0}));
    let e = fails(&mut far, "toposolid_import", text(&grid));
    assert!(e.contains(" km from the project's origin"), "{e}");
}

#[test]
fn a_grid_in_feet_is_placed_in_feet_its_heights_in_metres() {
    let foot = 1200.0 / 3937.0;
    let mut s = placed(json!({"crs": "EPSG:2263", "eastings": 990_000.0 * foot * 1e3, "northings": 200_000.0 * foot * 1e3}));
    let grid = "ncols 3\nnrows 3\nxllcenter 990000\nyllcenter 200000\ncellsize 100\n5 5 5\n5 5 5\n5 5 6\n";
    let r = run(&mut s, "toposolid_import", with(text(grid), json!({"crs": 2263})));
    let side = 200.0 * foot;
    assert!((r["area_m2"].as_f64().unwrap() - side * side).abs() < 0.01 && r["top"] == json!([5000.0, 6000.0]), "{r}");
    assert!(notes(&r).contains("heights are read as metres"), "{r}");
}

#[test]
fn what_a_grid_does_not_take_is_refused_and_what_only_it_takes() {
    let grid = asc((3, 3), (0.0, 0.0), 5.0, "", |x, y| Some(plane(x, y)));
    let mut s = high(0.0);
    for (key, v) in [
        ("position", json!("center")),
        ("at", json!([0, 0])),
        ("acquire", json!(true)),
        ("order", json!("xyz")),
        ("units", json!("m")),
        ("layers", json!(["a"])),
        ("simplify", json!(50)),
        ("ignore_loops_under", json!(1)),
        ("outliers", json!(true)),
    ] {
        let e = fails(&mut s, "toposolid_import", with(text(&grid), json!({key: v})));
        assert!(e.contains(&format!("`{key}`")) && e.contains("elevation grid"), "{e}");
    }
    run(&mut s, "toposolid_import", with(text(&grid), json!({"position": "shared", "acquire": false, "outliers": null})));
    for (key, v) in [("crs", json!(7791)), ("step", json!(2))] {
        let e = fails(&mut s, "toposolid_import", with(json!({"text": "0,0,0\n9,0,0\n0,9,0\n"}), json!({key: v})));
        assert!(e.contains(&format!("`{key}`")) && e.contains("elevation grid"), "{e}");
    }
    // A points file of that extension is still a points file.
    let path = write("terrain", "points.asc", "0 0 0\n9 0 0\n0 9 1\n");
    assert_eq!(run(&mut s, "toposolid_import", json!({"file": path}))["points"], 3);
}

// ---------- hostile files, and where files aren't read ----------

#[test]
fn hostile_grids_never_panic() {
    let mut s = high(0.0);
    let head = |cols: &str, rows: &str, x: &str, cell: &str| {
        format!("ncols {cols}\nnrows {rows}\nxllcenter {x}\nyllcenter {NORTH}\ncellsize {cell}\n")
    };
    let nine = "1 1 1\n1 1 1\n1 1 1\n";
    let x = format!("{EAST}");
    let good = head("3", "3", &x, "5");
    run(&mut s, "toposolid_import", text(&format!("{good}{nine}")));
    let bad: Vec<(String, &str)> = vec![
        (head("1000000000", "1000000000", &x, "5") + nine, "cells"),
        (head("18446744073709551615", "18446744073709551615", &x, "5") + nine, "cells"),
        (head("1000000000", "2", &x, "5") + nine, "cells"),
        (head("3", "3", &x, "0") + nine, "cellsize"),
        (head("3", "3", &x, "-5") + nine, "cellsize"),
        (head("3", "3", &x, "1e-9") + nine, "cellsize"),
        (head("3", "3", &x, "1e300") + nine, "cellsize"),
        (head("3", "3", &x, "nan") + nine, "cellsize"),
        (head("3", "3", "inf", "5") + nine, "xllcenter"),
        (head("3", "3", "1e300", "5") + nine, "xllcenter"),
        (head("0", "3", &x, "5") + nine, "ncols"),
        (head("1", "9", &x, "5") + nine, "ncols"),
        (head("-3", "3", &x, "5") + nine, "ncols"),
        (head("3.5", "3", &x, "5") + nine, "ncols"),
        (format!("{good}1 1 1\n1 1 1\n1 1"), "8"),
        (good.clone(), "0"),
        (format!("{good}{nine}1"), "more"),
        (format!("{good}1 1 1\n1 nan 1\n1 1 1\n"), "row 2, column 2"),
        (format!("{good}1 1 1\n1 1 1\n1 1 -inf\n"), "row 3, column 3"),
        (format!("{good}1 1 1\n1 1 1e400\n1 1 1\n"), "row 2, column 3"),
        (format!("{good}1 1 1\n1 -32768 1\n1 1 1\n"), "NODATA_value"),
        (format!("{good}1,5 1 1\n1 1 1\n1 1 1\n"), "row 1, column 1"),
        (format!("{good}{}", "1".repeat(100_000)), "row 1, column 1"),
        (format!("{good}1 1 1\n1 \u{e9}\u{0} 1\n1 1 1\n"), "row 2, column 2"),
        (format!("ncols 3\n{good}{nine}"), "twice"),
        (format!("ncols 3\nnrows 3\nxllcenter {x}\ncellsize 5\n{nine}"), "yllcorner"),
        (format!("ncols 3\nnrows 3\nxllcenter {x}\nxllcorner {x}\nyllcenter {NORTH}\ncellsize 5\n{nine}"), "twice"),
        (format!("ncols 3\nnrows 3\nxllcenter {x}\nyllcenter {NORTH}\ndx 5\ndy 4\n{nine}"), "dx"),
        (format!("{good}NODATA_value x\n{nine}"), "NODATA_value"),
        ("ncols".into(), "ncols"),
        ("ncols 3".into(), "nrows"),
    ];
    for (grid, words) in bad {
        let e = fails(&mut s, "toposolid_import", text(&grid));
        assert!(e.contains(words) && e.len() < 700, "{words}: {}", e.chars().take(700).collect::<String>());
    }
    // Cut at any byte it is refused or read, and never more than that.
    let whole = format!("{good}{nine}");
    for n in 0..whole.len() {
        let _ = s.execute("toposolid_import", &text(&whole[..n]));
    }
    // Checked with holes at every other cell, and with one ragged edge: refused or ground, in good time.
    let start = std::time::Instant::now();
    for z in [
        |c: usize, r: usize| (c + r).is_multiple_of(2),
        |c: usize, r: usize| !(c.is_multiple_of(3) && r.is_multiple_of(3)),
        |c: usize, r: usize| c * 7919 % 101 > r % 89,
    ] {
        let grid = asc((400, 400), (0.0, 0.0), 1.0, "", |x, y| z(x as usize, y as usize).then_some(120.0));
        if let Ok(r) = s.execute("toposolid_import", &text(&grid)) {
            assert!(ground(&s, &r).shape.points.iter().all(|p| p.z.abs() < 1e-6), "{r}");
        }
    }
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    // A boundary of many teeth over many rows crosses them more often than there may be points: thinned in a few goes.
    let start = std::time::Instant::now();
    let (teeth, rows) = (4500, 3000);
    let grid = asc((100, rows), (0.0, 0.0), 1.0, "", |_, _| Some(121.0));
    let wide = 99_000.0 / (2 * teeth) as f64;
    let tooth = |i: usize| [[(2 * i) as f64 * wide + 2.0, 2000.0], [(2 * i + 1) as f64 * wide, (rows - 2) as f64 * 1e3]];
    let ring: Vec<[f64; 2]> = (0..teeth).flat_map(tooth).chain([[98_999.0, 1000.0], [1.0, 1000.0]]).collect();
    match s.execute("toposolid_import", &with(text(&grid), json!({"boundary": ring}))) {
        Ok(r) => assert!(r["points"].as_u64().unwrap() as usize <= MAX_TOPO_POINTS && r["grid"]["step"].as_u64().unwrap() > 1, "{r}"),
        Err(e) => assert!(e.contains("simpler `boundary`"), "{e}"),
    }
    assert!(start.elapsed().as_secs() < 90, "{:?}", start.elapsed());
    // Boundaries that are no outline.
    for b in [
        json!([]),
        json!([[0, 0]]),
        json!([[0, 0], [9000, 9000], [9000, 0], [0, 9000]]),
        json!(5),
        json!("x"),
        json!([[0, 0], [1, 0], [1e300, 5]]),
    ] {
        fails(&mut s, "toposolid_import", with(text(&whole), json!({"boundary": b})));
    }
}

#[test]
fn a_grid_is_read_from_a_file_only_where_a_session_may() {
    use crate::central::{Replica, folder::Folder};
    use crate::cowork::{Place, place};
    let grid = asc((3, 3), (0.0, 0.0), 5.0, "", |x, y| Some(plane(x, y)));
    // A GeoTIFF is `file` too, which is refused by the parameter and not by what is in it.
    let file = json!({"file": write("terrain-fence", "g.asc", &grid), "crs": 7791});
    let command = crate::engine::find("toposolid_import").unwrap();
    assert_eq!(crate::engine::touches_files(command, &file), Some(crate::engine::Files::Read));
    let mut s = high(0.0);
    let e = s.script_dry_run(&format!("toposolid_import {file}")).unwrap_err();
    assert!(e.contains("dry run touches no file"), "{e}");
    assert!(matches!(place("toposolid_import", &file), Place::Refused(_)));
    let root = tempfile::tempdir().unwrap();
    let folder = Folder::create_at(root.path(), (*s.model).clone()).unwrap();
    let mut replica = Replica::join_folder(&folder, "author").unwrap();
    let e = replica.run("toposolid_import", &file).unwrap_err();
    assert!(e.contains("central folder"), "{e}");
}

// ---------- what reads the ground of a turned grid ----------

/// A grid's columns and rows of 5 m cells, as [`turned`] has them.
const CELLS: (usize, usize) = (40, 33);

/// A smooth ground of 5 m cells on a site turned `rotation` degrees, whose rows and columns run askew of the project's axes: its
/// triangulation has hairline triangles along them, hundreds of metres long and thinner than a millimetre.
fn turned(rotation: f64) -> (Session, Value) {
    let mut s = high(rotation);
    let r = run(&mut s, "toposolid_import", text(&asc(CELLS, (0.0, 0.0), 5.0, "", |x, y| Some(rolling(x, y)))));
    (s, r)
}

/// The middles of its cells, in the project, and how high the formula has the ground there, mm in the project's z.
fn middles(s: &Session) -> Vec<(P2, f64)> {
    let cells = (0..CELLS.0).flat_map(|c| (0..CELLS.1).map(move |r| (c as f64 * 5.0, r as f64 * 5.0)));
    cells.map(|(x, y)| (in_project(s, x, y), (rolling(x, y) - HIGH) * 1e3)).collect()
}

/// The place `x` east and `y` north of the site, metres, in the project.
fn in_project(s: &Session, x: f64, y: f64) -> P2 {
    let [a, b, _] = s.model.site().to_internal([(EAST + x) * 1e3, (NORTH + y) * 1e3, 0.0]);
    P2(a, b)
}

/// How high the formula has the ground at `q`, mm in the project's z.
fn formula(s: &Session, q: P2) -> f64 {
    let [e, n, _] = s.model.site().to_shared([q.0, q.1, 0.0]);
    (rolling(e / 1e3 - EAST, n / 1e3 - NORTH) - HIGH) * 1e3
}

const TURNS: [f64; 6] = [0.0, 17.0, 30.0, 45.0, 72.5, -112.5];

#[test]
fn a_cell_s_middle_reads_its_own_height_however_the_site_is_turned() {
    let mut wrong = Vec::new();
    for rotation in TURNS {
        let (mut s, r) = turned(rotation);
        let cells = middles(&s);
        let at: Vec<[f64; 2]> = cells.iter().map(|(q, _)| [q.0, q.1]).collect();
        // Read by `ground_at`, alone and among all the ground there is; and through a toposurface of the same points.
        let points: Vec<[f64; 3]> = ground(&s, &r).shape.points.iter().map(|p| [p.at.0, p.at.1, p.z]).collect();
        let surface = run(&mut s, "toposurface", json!({"points": points}));
        for (who, id) in [("toposolid", &r["id"]), ("toposurface", &surface["id"])] {
            let read = run(&mut s, "ground_at", json!({"points": at, "id": id}));
            let off = read["points"].as_array().unwrap().iter().zip(&cells).map(|(got, (_, z))| match got["z"].as_f64() {
                Some(got) => (got - z).abs(),
                None => f64::INFINITY,
            });
            let off: Vec<f64> = off.filter(|d| *d > 5.0).collect();
            if !off.is_empty() {
                wrong.push(format!(
                    "{who} at {rotation}: {} of {}, by up to {:.0} mm",
                    off.len(),
                    cells.len(),
                    off.iter().fold(0.0, |a, b| b.max(a))
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn what_stands_on_a_turned_grid_stands_on_its_ground() {
    let mut wrong = Vec::new();
    for rotation in TURNS {
        let (mut s, r) = turned(rotation);
        // Scattered things, and a row of them down each edge: each at the ground's height, within what a 5 m cell bends.
        let kinds = json!([{"family": "Chair"}]);
        let p = json!({"families": kinds, "host": r["id"], "pattern": "grid", "spacing": 9000, "inset": 0});
        let ids: Vec<u64> = serde_json::from_value(run(&mut s, "scatter", p)["ids"].clone()).unwrap();
        assert!(ids.len() > 300, "{}", ids.len());
        let ring = ground(&s, &r).boundary.clone();
        let line: Vec<[f64; 2]> = ring.iter().map(|q| [q.0, q.1]).collect();
        let row = run(&mut s, "hedge", json!({"plant": "Chair", "line": line, "spacing": 5000, "host": r["id"]}));
        let ids: Vec<u64> = ids.into_iter().chain(serde_json::from_value::<Vec<u64>>(row["ids"].clone()).unwrap()).collect();
        let off = ids.iter().filter_map(|id| match s.model.elements.get(*id) {
            Some(Element::Component(c)) => Some((c.offset - formula(&s, c.at)).abs()),
            _ => None,
        });
        let worst = off.fold(0.0, f64::max);
        if worst > 30.0 {
            wrong.push(format!("scattered at {rotation}: {worst:.0} mm"));
        }
        // Walls: along a row of cells, along the edges of the ground, and across it; read at every metre of each.
        let on = crate::site::ground::Ground::of(&s.model, None);
        let (w, e, n) = (0.0, 195.0, 160.0);
        let edges = [((w, 0.0), (e, 0.0)), ((e, 0.0), (e, n)), ((e, n), (w, n)), ((w, n), (w, 0.0))];
        for (a, b) in edges.into_iter().chain([((w, 80.0), (e, 80.0)), ((3.0, 7.0), (190.0, 121.0))]) {
            let (from, to) = (in_project(&s, a.0, a.1), in_project(&s, b.0, b.1));
            let line = match crate::site::retaining::under(&on, from, to) {
                Ok(line) => line,
                Err(q) => {
                    wrong.push(format!("a wall {a:?} to {b:?} at {rotation}: no ground at {q:?}"));
                    continue;
                }
            };
            let along = (to - from).unit();
            let mut worst = 0f64;
            for w in line.windows(2) {
                let ((s0, z0), (s1, z1)) = (w[0], w[1]);
                for k in 0..=8 {
                    let t = f64::from(k) / 8.0;
                    worst = worst.max((z0 + (z1 - z0) * t - formula(&s, from + along * (s0 + (s1 - s0) * t))).abs());
                }
            }
            if worst > 30.0 {
                wrong.push(format!("a wall {a:?} to {b:?} at {rotation}: {worst:.0} mm"));
            }
        }
        // The ground's own corners, its outline's middles and its points still find it.
        let t = ground(&s, &r);
        let edges = geom::ring_edges(&t.boundary).flat_map(|(a, b)| [a, (a + b) * 0.5]);
        let (mut lost, mut worst) = (0, 0f64);
        for q in edges.chain(t.shape.points.iter().map(|p| p.at)) {
            match on.height(q) {
                Some(z) => worst = worst.max((z - formula(&s, q)).abs()),
                None => lost += 1,
            }
        }
        if lost > 0 || worst > 30.0 {
            wrong.push(format!("the ground's own points at {rotation}: {lost} with none, the others by up to {worst:.0} mm"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_thin_steep_piece_decides_neither_a_spot_nor_the_shape_tools_reading() {
    // Level ground with a split line across it, and 1.4 mm to one side of the line a point 3 m down: a hairline triangle between
    // the line and the point, all but upright.
    let mut s = Session::new();
    let mut wrong = Vec::new();
    let square = json!([[0, 0], [10000, 0], [10000, 10000], [0, 10000]]);
    for side in [1.0, -1.0] {
        let id = run(&mut s, "toposolid", json!({"boundary": square}))["id"].as_u64().unwrap();
        let (west, east) = (P2(2000.0, 5000.0), P2(8000.0, 5000.0));
        let point = |at: P2, z: f64| ShapePoint { at, z, ..Default::default() };
        let shape = s.model_mut().elements.get_mut(id).and_then(Element::shape_mut).unwrap();
        shape.points = vec![point(west, 0.0), point(east, 0.0), point(P2(5000.0, 5000.0 + 1.4 * side), -3000.0)];
        shape.lines = vec![SplitLine { a: west, b: east, ..Default::default() }];
        let f = s.model.shapeable(id).unwrap();
        assert!(s.model.floor_faces(&f).iter().any(|(ring, _)| geom::area(ring).abs() < 4300.0), "no hairline piece");
        let level = s.model.floor_top(&f).at(P2(0.0, 0.0));
        let on = crate::site::ground::Ground::of(&s.model, Some(id));
        for q in [P2(5000.0, 5000.0 - 0.5 * side), P2(4000.0, 5000.0 - 0.2 * side), P2(5000.0, 5000.0), P2(6000.0, 5000.0 - 0.8 * side)] {
            for (who, got) in [
                ("the ground", on.height(q)),
                ("a spot slope's plane", s.model.top_plane_at(id, q).map(|p| p.at(q))),
                ("the shape tools", Some(level + s.model.shape_height(&f, q))),
            ] {
                if got.is_none_or(|got| (got - level).abs() > 1.0) {
                    wrong.push(format!("{who} at {q:?}: {got:?}, not {level}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_higher_ground_with_a_finely_divided_rim_is_read_up_to_its_edge() {
    // A round ground of 240 points, 12 m over a level one: along some of its rim every piece within a millimetre is a hairline.
    let mut s = Session::new();
    run(&mut s, "toposolid", json!({"boundary": [[0, -6000], [12000, -6000], [12000, 10000], [0, 10000]]}));
    let (c, radius, n) = (P2(6010.407640085654, 1767.7669529663688), 1800.0, 240);
    let part = std::f64::consts::TAU / f64::from(n);
    let round = |a: f64, r: f64| c + P2(a.cos(), a.sin()) * r;
    let rim: Vec<[f64; 3]> = (0..n)
        .map(|i| f64::from(i) * part)
        .map(|a| (round(a, radius), 12_000.0 + 300.0 * (2.0 * a).sin()))
        .map(|(q, z)| [q.0, q.1, z])
        .collect();
    let upper = run(&mut s, "toposolid", json!({"points": rim}))["id"].as_u64().unwrap();
    // Beside each corner of the rim and between two, one to three millimetres inside the straight edges.
    let mut asked = vec![P2(6745.769490979217, 3409.1724317782773)];
    for i in 0..n {
        for t in [0.02, 0.09, 0.25, 0.5, 0.75, 0.91, 0.98] {
            let edge = radius * (part / 2.0).cos() / ((t - 0.5) * part).cos();
            asked.extend([1.05, 1.35, 1.7, 2.2, 3.0].map(|d| round((f64::from(i) + t) * part, edge - d)));
        }
    }
    let on = crate::site::ground::Ground::of(&s.model, None);
    let under: Vec<_> =
        asked.iter().map(|q| (*q, on.at(*q))).filter(|(_, at)| at.is_none_or(|(id, z, _)| id != upper || z < 11_600.0)).collect();
    assert!(under.is_empty(), "{} of {} read the ground under it: {:?}", under.len(), asked.len(), under.first());
    // Water falls on it there too, not on the ground under it.
    let net = crate::site::flow::Net::of(&s.model, None).unwrap();
    let falls = |q: &P2| net.piece_at(*q).and_then(|(i, _)| net.of.get(i as usize).copied());
    let through: Vec<_> = asked.iter().filter(|q| falls(q) != Some(upper)).collect();
    assert!(through.is_empty(), "water runs under it at {} of {}: {:?}", through.len(), asked.len(), through.first());
}
