//! Map layers through `import_cad`: a GeoJSON file lands where its coordinates are on the project's map system, in layers, and
//! what it can't be placed by is refused. The sites are invented: round numbers on the grid, of no place in particular.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::cad::Cad;
use crate::dxf::{Shape, Z};
use crate::engine::Session;
use crate::geom::P2;
use crate::gis::{Header, MAX_FEATURES, MAX_MARKS, MAX_POINTS};
use crate::model::{CadImport, Element, Id, cad_place};
use crate::render::{self, Rgb};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

/// The error a command is refused with, the model as it was.
fn fails(s: &mut Session, id: &str, p: Value) -> String {
    let before = s.model.to_json().unwrap();
    match s.execute(id, &p) {
        Ok(v) => panic!("{id} {p} was taken: {v}"),
        Err(e) => {
            assert!(s.model.to_json().unwrap() == before, "{id} {p} changed the model");
            e
        }
    }
}

fn dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bimcraft-gis-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(test: &str, name: &str, text: impl AsRef<[u8]>) -> String {
    let path = dir(test).join(name);
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

/// A project on `code`, its origin at `east`, `north` (metres).
fn site(code: u32, east: f64, north: f64) -> Session {
    placed(json!({"crs": format!("EPSG:{code}"), "eastings": east * 1000.0, "northings": north * 1000.0}))
}

fn placed(georeference: Value) -> Session {
    let mut s = Session::new();
    run(&mut s, "georeference", georeference);
    s
}

/// The invented site: on the central meridian of UTM 32N, at 45 degrees north.
const EAST: f64 = 500_000.0;
const NORTH: f64 = 4_982_950.0;

fn rdn() -> Session {
    site(7791, EAST, NORTH)
}

fn feature(properties: Value, kind: &str, coordinates: Value) -> Value {
    json!({"type": "Feature", "properties": properties, "geometry": {"type": kind, "coordinates": coordinates}})
}

/// A collection in the system `crs` names (none for one that names none).
fn collection(crs: Option<&str>, features: Vec<Value>) -> String {
    let mut c = json!({"type": "FeatureCollection", "features": features});
    if let Some(name) = crs {
        c["crs"] = json!({"type": "name", "properties": {"name": name}});
    }
    c.to_string()
}

/// A square of `side` from `x`, `y`, closed as GeoJSON closes a ring.
fn square(x: f64, y: f64, side: f64) -> Value {
    json!([[[x, y], [x + side, y], [x + side, y + side], [x, y + side], [x, y]]])
}

fn parcels(crs: Option<&str>) -> String {
    let at = |dx: f64, side: f64, using: &str| feature(json!({"use": using}), "Polygon", square(EAST + dx, NORTH + 10.0, side));
    collection(crs, vec![at(0.0, 20.0, "housing"), at(30.0, 20.0, "housing"), at(60.0, 40.0, "park")])
}

fn import<'s>(s: &'s Session, r: &Value) -> (Id, &'s CadImport, &'s Cad) {
    let id = r["id"].as_u64().unwrap();
    match s.model.elements.get(id) {
        Some(Element::CadImport(ci)) => (id, ci, &s.model.cads[&ci.cad]),
        e => panic!("{e:?}"),
    }
}

/// Every point of what `r` brought in, where it is in the model.
fn points(s: &Session, r: &Value) -> Vec<P2> {
    let (_, ci, cad) = import(s, r);
    let at = cad_place(ci);
    let each = |sh: &Shape| match sh {
        Shape::Polyline { pts, .. } => pts.clone(),
        Shape::Point(p) => vec![*p],
        _ => Vec::new(),
    };
    cad.dxf().entities.iter().flat_map(|e| each(&e.shape)).map(at).collect()
}

fn notes(r: &Value) -> String {
    r["notes"].as_array().map_or(String::new(), |a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"))
}

fn drawn(s: &Session, colour: impl Fn(Rgb) -> bool) -> usize {
    let level = s.model.levels()[0].0;
    let pm = tiny_skia::Pixmap::decode_png(&render::png(&render::plan(&s.model, level, 600, 600)).unwrap()).unwrap();
    pm.pixels().iter().map(|p| p.demultiply()).filter(|p| colour(Rgb(p.red(), p.green(), p.blue()))).count()
}

// ---------- where it lands ----------

#[test]
fn a_file_in_the_project_s_system_lands_on_its_own_numbers() {
    let mut s = site(7792, 480_123.0, 4_649_876.0);
    let corners = [[480_150.25, 4_649_900.5], [480_190.75, 4_649_901.125], [480_185.333, 4_649_940.001]];
    let ring: Vec<[f64; 2]> = corners.iter().chain(&corners[..1]).copied().collect();
    let text = collection(Some("urn:ogc:def:crs:EPSG::7792"), vec![feature(json!({}), "Polygon", json!([ring]))]);
    let r = run(&mut s, "import_cad", json!({"path": write("own", "plot.geojson", text)}));
    let want = corners.map(|[e, n]| s.model.site().to_internal([e * 1000.0, n * 1000.0, 0.0]));
    let got = points(&s, &r);
    assert_eq!(got.len(), 3, "the closing point isn't repeated: {r}");
    for (g, w) in got.iter().zip(&want) {
        assert!(g.dist(P2(w[0], w[1])) < 0.01, "{g:?} against {w:?}");
    }
    assert_eq!(
        (r["map"]["converted"].as_bool(), r["map"]["heights"].as_str(), r["cad"].as_str()),
        (Some(false), Some("none"), Some("plot"))
    );
    assert_eq!(r["map"]["file_crs"], json!({"code": 7792, "name": "RDN2008 / UTM zone 33N"}));
    assert_eq!((&r["map"]["site_crs"], r["map"]["features"].as_u64()), (&r["map"]["file_crs"], Some(1)));
    assert_eq!((notes(&r).as_str(), r["elevations"]["count"].as_u64()), ("", Some(0)), "nothing to say of it: {r}");
}

#[test]
fn a_longitude_latitude_file_lands_where_the_projector_puts_it() {
    let mut s = rdn();
    let line = [[9.0, 45.0], [9.001, 45.0005], [8.999, 45.001]];
    let doc = feature(json!(null), "LineString", json!(line));
    let r = run(&mut s, "import_cad", json!({"path": write("lonlat", "way.json", format!("\u{feff}{doc}"))}));
    let projector = crate::geo::Projector::of(&s.model).unwrap();
    for (g, [lon, lat]) in points(&s, &r).iter().zip(line) {
        let w = projector.point(lon, lat).unwrap();
        assert!(g.dist(w) < 0.1, "{g:?} against {w:?}");
    }
    // The first on the central meridian, at PROJ's own northing of 45 degrees: 0.4 m north of the origin.
    assert!(points(&s, &r)[0].dist(P2(0.0, 400.226_552)) < 1.0, "{:?}", points(&s, &r));
    assert_eq!((r["map"]["converted"].as_bool(), r["map"]["file_crs"]["code"].as_u64()), (Some(true), Some(4326)));
    assert!(notes(&r).contains("EPSG:4326 (WGS 84)") && notes(&r).contains("converted to EPSG:7791"), "{r}");
    // A system on another frame takes the degrees too, and says how good that is.
    let mut s = site(3003, 1_500_000.0, 4_982_950.0);
    let r = run(&mut s, "import_cad", json!({"path": write("lonlat", "way.json", doc.to_string())}));
    assert!(notes(&r).contains("good to a metre or so"), "{r}");
}

#[test]
fn a_turned_scaled_and_raised_site_places_all_four_corners() {
    let place = |height: f64| {
        placed(json!({"crs": "EPSG:7791", "eastings": EAST * 1000.0, "northings": NORTH * 1000.0, "height": height,
            "rotation": 30, "scale": 0.9996}))
    };
    let corners = [[0.0, 0.0], [100.0, 0.0], [100.0, 50.0], [0.0, 50.0]].map(|[x, y]| [EAST + x, NORTH + y, 118.5]);
    let path = write("turned", "plot.geojson", collection(Some("EPSG:7791"), vec![feature(json!({}), "Polygon", json!([corners]))]));
    let mut seen = Vec::new();
    for height in [120_000.0, 0.0] {
        let mut s = place(height);
        let r = run(&mut s, "import_cad", json!({"path": path}));
        let got = points(&s, &r);
        for (g, [e, n, _]) in got.iter().zip(corners) {
            let w = s.model.site().to_internal([e * 1000.0, n * 1000.0, 0.0]);
            assert!(g.dist(P2(w[0], w[1])) < 0.01, "{g:?} against {w:?}");
        }
        assert_eq!((r["elevations"]["min"].as_f64(), r["elevations"]["max"].as_f64()), (Some(118_500.0), Some(118_500.0)), "{r}");
        assert_eq!((r["map"]["heights"].as_str(), r["unit"].as_str()), (Some("as in the file; reference unverified"), Some("m")));
        seen.push(got);
    }
    assert_eq!(seen[0], seen[1], "the plan doesn't move with the site's height");
}

#[test]
fn the_same_grid_under_another_name_passes_and_says_so() {
    for (file, at) in [(32632, 7791), (25832, 7791), (6708, 7792)] {
        let mut s = site(at, EAST, NORTH);
        let text = collection(Some(&format!("EPSG:{file}")), vec![feature(json!({}), "Polygon", square(EAST + 5.0, NORTH + 6.0, 10.0))]);
        let r = run(&mut s, "import_cad", json!({"path": write("same", &format!("{file}.geojson"), text)}));
        assert!(points(&s, &r)[0].dist(P2(5000.0, 6000.0)) < 0.01, "its own numbers: {r}");
        assert_eq!(r["map"]["converted"], false);
        let n = notes(&r);
        assert!(n.contains(&format!("EPSG:{file} (")) && n.contains(&format!("EPSG:{at} (")) && n.contains("nothing was corrected"), "{n}");
    }
}

#[test]
fn another_projected_system_is_refused_naming_both() {
    let mut s = rdn();
    for (code, name) in [(3003, "Monte Mario / Italy zone 1"), (32633, "WGS 84 / UTM zone 33N"), (4265, "Monte Mario")] {
        let path = write("other", "plot.geojson", parcels(Some(&format!("EPSG:{code}"))));
        let e = fails(&mut s, "import_cad", json!({"path": path}));
        assert!(e.contains(&format!("EPSG:{code} ({name})")) && e.contains("EPSG:7791 (RDN2008 / UTM zone 32N)"), "{e}");
        assert!(e.contains("plot.geojson") && e.contains("doesn't convert between them"), "{e}");
    }
    let path = write("other", "plot.geojson", parcels(Some("EPSG:64000")));
    let e = fails(&mut s, "import_cad", json!({"path": path}));
    assert!(e.contains("EPSG:64000 isn't a CRS this version knows"), "{e}");
}

#[test]
fn a_file_that_names_no_system_is_asked_for_one() {
    let mut s = rdn();
    let path = write("none", "plots.geojson", parcels(None));
    let e = fails(&mut s, "import_cad", json!({"path": path}));
    assert!(
        e.contains("plots.geojson doesn't say") && e.contains("aren't longitude and latitude") && e.contains("\"crs\": \"EPSG:7792\""),
        "{e}"
    );
    for crs in [json!("EPSG:7791"), json!(7791)] {
        let r = run(&mut s, "import_cad", json!({"path": path, "crs": crs}));
        assert_eq!((r["map"]["file_crs"]["code"].as_u64(), notes(&r).as_str()), (Some(7791), ""), "{r}");
        run(&mut s, "undo", json!({}));
    }
    // A `crs` of null, one linked and one that can't be read name none, whatever the numbers look like.
    for crs in [json!(null), json!({"type": "link", "properties": {"href": "x"}}), json!({"properties": {"name": "EPSG:x"}}), json!(5)] {
        let mut doc = feature(json!({}), "Point", json!([9.0, 45.0]));
        doc["crs"] = crs.clone();
        let e = fails(&mut s, "import_cad", json!({"path": write("none", "p.geojson", doc.to_string())}));
        assert!(e.contains("doesn't say what map system") && !e.contains("aren't"), "{crs}: {e}");
    }
    // The ways a file names its system.
    for name in ["EPSG:7791", "urn:ogc:def:crs:EPSG::7791", "urn:ogc:def:crs:EPSG:9.8:7791", "http://www.opengis.net/def/crs/EPSG/0/7791"] {
        let r = run(&mut s, "import_cad", json!({"path": write("none", "named.geojson", parcels(Some(name)))}));
        assert_eq!(r["map"]["file_crs"]["code"], 7791, "{name}");
        run(&mut s, "undo", json!({}));
    }
    let doc = collection(Some("urn:ogc:def:crs:OGC:1.3:CRS84"), vec![feature(json!({}), "Point", json!([9.0, 45.0]))]);
    let r = run(&mut s, "import_cad", json!({"path": write("none", "crs84.geojson", doc)}));
    assert_eq!((r["map"]["file_crs"]["code"].as_u64(), r["map"]["converted"].as_bool()), (Some(4326), Some(true)));
    // One that contradicts the file wins, and is said.
    let r = run(&mut s, "import_cad", json!({"path": write("none", "wrong.geojson", parcels(Some("EPSG:3003"))), "crs": 7791}));
    assert!(notes(&r).contains("EPSG:3003") && notes(&r).contains("the `crs` given"), "{r}");
    let path = write("none", "wrong2.geojson", parcels(None));
    for crs in [json!("Gauss"), json!(-3), json!([1]), json!(7791.5)] {
        assert!(fails(&mut s, "import_cad", json!({"path": path, "crs": crs})).contains("`crs` is the EPSG code"), "{crs}");
    }
}

#[test]
fn without_a_map_system_the_error_says_how_to_set_one() {
    let mut s = Session::new();
    let lonlat = collection(None, vec![feature(json!({}), "Point", json!([9.0, 45.0]))]);
    let e = fails(&mut s, "import_cad", json!({"path": write("nomap", "p.geojson", lonlat)}));
    assert!(e.contains("no place on Earth") && e.contains("`location"), "{e}");
    assert!(e.contains("; for this file: ") && e.contains("EPSG:32632 (WGS 84 / UTM zone 32N)"), "systems for its place: {e}");
    let e = fails(&mut s, "import_cad", json!({"path": write("nomap", "q.geojson", parcels(Some("EPSG:7791")))}));
    assert!(e.contains("no place on Earth") && e.contains("; this file is in EPSG:7791 (RDN2008 / UTM zone 32N)"), "{e}");
}

#[test]
fn a_map_past_what_a_model_reaches_is_refused_and_told_how_far() {
    let mut s = rdn();
    let far = collection(None, vec![feature(json!({}), "LineString", json!([[9.0, 20.0], [9.1, 20.0]]))]);
    let e = fails(&mut s, "import_cad", json!({"path": write("far", "p.geojson", far)}));
    assert!(e.contains("the map lands 277") && e.contains(" km from the project's origin") && !e.contains("acquire"), "{e}");
}

// ---------- what it draws ----------

#[test]
fn every_geometry_type_is_drawn() {
    let mut s = rdn();
    let at = |x: f64, y: f64| json!([EAST + x, NORTH + y]);
    let hole = json!([at(2.0, 2.0), at(2.0, 4.0), at(4.0, 4.0), at(2.0, 2.0)]);
    let outer = square(EAST, NORTH, 10.0)[0].clone();
    let nested = json!({"type": "GeometryCollection", "geometries": [
        {"type": "Point", "coordinates": at(1.0, 1.0)},
        {"type": "GeometryCollection", "geometries": [{"type": "LineString", "coordinates": [at(0.0, 0.0), at(5.0, 5.0)]}]},
    ]});
    let text = collection(
        Some("EPSG:7791"),
        vec![
            feature(json!({"k": "point"}), "Point", at(1.0, 2.0)),
            feature(json!({"k": "multipoint"}), "MultiPoint", json!([at(1.0, 2.0), at(3.0, 2.0)])),
            feature(json!({"k": "line"}), "LineString", json!([at(1.0, 2.0), at(3.0, 2.0), at(3.0, 9.0)])),
            feature(json!({"k": "multiline"}), "MultiLineString", json!([[at(1.0, 2.0), at(3.0, 2.0)], [at(1.0, 3.0), at(3.0, 3.0)]])),
            feature(json!({"k": "polygon"}), "Polygon", json!([outer, hole])),
            feature(json!({"k": "multipolygon"}), "MultiPolygon", json!([[outer, hole], [square(EAST + 20.0, NORTH, 5.0)[0]]])),
            json!({"type": "Feature", "properties": {"k": "collection"}, "geometry": nested}),
            json!({"type": "Feature", "properties": {"k": "nothing"}, "geometry": null}),
            feature(json!({"k": "nothing"}), "LineString", json!([at(1.0, 2.0)])),
            feature(json!({"k": "nothing"}), "Polygon", json!([[at(1.0, 2.0), at(3.0, 2.0), at(1.0, 2.0)]])),
        ],
    );
    let r = run(&mut s, "import_cad", json!({"path": write("types", "all.geojson", text), "layer_by": "k"}));
    let (_, _, cad) = import(&s, &r);
    let on = |layer: &str| {
        let kinds: Vec<String> = cad
            .dxf()
            .entities
            .iter()
            .filter(|e| e.layer == layer)
            .map(|e| match &e.shape {
                Shape::Polyline { pts, closed } => format!("{}{}", if *closed { "ring" } else { "line" }, pts.len()),
                s => crate::cad::kind(s).to_string(),
            })
            .collect();
        kinds.join(" ")
    };
    assert_eq!(on("point"), "point circle");
    assert_eq!(on("multipoint"), "point circle point circle");
    assert_eq!(on("line"), "line3");
    assert_eq!(on("multiline"), "line2 line2");
    assert_eq!(on("polygon"), "ring4 ring3", "the hole is an outline of its own");
    assert_eq!(on("multipolygon"), "ring4 ring3 ring4");
    assert_eq!(on("collection"), "point circle line2");
    assert_eq!(on("nothing"), "");
    assert_eq!(cad.dxf().unit, "m");
    let left = r["map"]["left_out"].as_object().unwrap();
    assert_eq!(left.values().filter_map(Value::as_u64).sum::<u64>(), 3, "{r}");
    assert_eq!((r["map"]["features"].as_u64(), &r["map"]["fields"]), (Some(10), &json!(["k"])));
}

#[test]
fn heights_survive() {
    let mut s = rdn();
    let at = |x: f64, y: f64, z: f64| json!([EAST + x, NORTH + y, z]);
    let text = collection(
        Some("EPSG:7791"),
        vec![
            feature(json!({"k": "contour"}), "LineString", json!([at(0.0, 0.0, 120.5), at(9.0, 0.0, 120.5)])),
            feature(json!({"k": "track"}), "LineString", json!([at(0.0, 5.0, 101.0), at(9.0, 5.0, 102.0), at(9.0, 9.0, 104.25)])),
            feature(json!({"k": "spot"}), "Point", at(0.0, 20.0, -3.0)),
            feature(json!({"k": "some"}), "LineString", json!([at(0.0, 30.0, 7.0), [EAST + 9.0, NORTH + 30.0]])),
        ],
    );
    let r = run(&mut s, "import_cad", json!({"path": write("heights", "h.geojson", text), "layer_by": "k"}));
    let layers = &r["elevations"]["layers"];
    assert_eq!(layers["contour"], json!({"count": 1, "min": 120_500.0, "max": 120_500.0}), "{r}");
    assert_eq!(layers["track"], json!({"count": 1, "min": 101_000.0, "max": 104_250.0}));
    assert_eq!(layers["spot"], json!({"count": 1, "min": -3_000.0, "max": -3_000.0}));
    assert!(layers.get("some").is_none(), "half a line's heights are none: {r}");
    assert!(r["map"]["left_out"].as_object().unwrap().keys().any(|k| k.contains("heights")), "{r}");
    let (id, _, cad) = import(&s, &r);
    let z = |layer: &str| cad.dxf().entities.iter().find(|e| e.layer == layer).unwrap().z.clone();
    assert_eq!((z("contour"), z("some")), (Some(Z::Flat(120.5)), None));
    assert_eq!(z("track"), Some(Z::Each(vec![101.0, 102.0, 104.25])));
    let q = run(&mut s, "cad_query", json!({"id": id, "at": [9000, 7000]}));
    assert_eq!((q["layer"].as_str(), &q["z"]), (Some("track"), &json!([101_000.0, 102_000.0, 104_250.0])), "{q}");
    assert_eq!(r["map"]["heights"], "as in the file; reference unverified");
    // A standard file's heights are the ellipsoid's, and the reply says so; this one named its system.
    assert!(!notes(&r).contains("ellipsoid"));
    let lonlat = feature(json!({}), "Point", json!([9.0, 45.0, 160.0])).to_string();
    let r = run(&mut s, "import_cad", json!({"path": write("heights", "std.geojson", lonlat)}));
    assert!(notes(&r).contains("ellipsoid") && r["elevations"]["max"].as_f64() == Some(160_000.0), "{r}");
}

#[test]
fn layer_by_splits_and_hiding_a_layer_removes_its_pixels() {
    let mut s = rdn();
    let r = run(&mut s, "import_cad", json!({"path": write("layers", "p.geojson", parcels(Some("EPSG:7791"))), "layer_by": "use"}));
    let (id, _, cad) = import(&s, &r);
    let names: Vec<&str> = cad.dxf().layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["housing", "park"]);
    // A thin line's pixels are mostly paper: any colour in them is the map's, since the rest of the plan is ink.
    let colored = |c: Rgb| c.0.max(c.1).max(c.2) - c.0.min(c.1).min(c.2) > 8;
    let all = drawn(&s, colored);
    run(&mut s, "cad_layers", json!({"id": id, "hide": ["park"]}));
    let housing = drawn(&s, colored);
    assert!(all > housing && housing > 50, "{all} pixels with the park, {housing} without");
    run(&mut s, "cad_layers", json!({"id": id, "hide": ["housing"]}));
    assert_eq!(drawn(&s, colored), 0);
    // `layers` shows some from the start.
    let r = run(&mut s, "import_cad", json!({"cad": "p", "layers": ["park"]}));
    assert!(import(&s, &r).1.hidden.contains("housing"));
}

#[test]
fn a_point_shows_as_a_circle_of_its_size() {
    // On a site whose grid is scaled, the circle is its size in the model all the same.
    let mut s = placed(json!({"crs": "EPSG:7791", "eastings": EAST * 1000.0, "northings": NORTH * 1000.0, "scale": 0.5}));
    let trees = |x: f64| feature(json!({}), "Point", json!([EAST + x, NORTH]));
    let path = write("points", "trees.geojson", collection(Some("EPSG:7791"), vec![trees(0.0), trees(5.0)]));
    let r = run(&mut s, "import_cad", json!({"path": path, "point_size": 3000}));
    let (_, ci, cad) = import(&s, &r);
    let radii: Vec<f64> =
        cad.dxf().entities.iter().filter_map(|e| if let Shape::Circle { r, .. } = e.shape { Some(r * ci.scale) } else { None }).collect();
    assert!(radii.len() == 2 && radii.iter().all(|r| (r - 1500.0).abs() < 1e-6), "{radii:?}");
    let inked = |c: Rgb| c.0 < 240;
    let with = drawn(&s, inked);
    run(&mut s, "undo", json!({}));
    let r = run(&mut s, "import_cad", json!({"path": path, "point_size": 0}));
    assert_eq!((r["entities"].as_u64(), points(&s, &r).len()), (Some(2), 2), "the points are kept");
    let without = drawn(&s, inked);
    assert!(with > without + 50, "{with} inked pixels with circles, {without} without");
    run(&mut s, "undo", json!({}));
    for size in [json!(-1), json!(1_000_001), json!("big")] {
        assert!(fails(&mut s, "import_cad", json!({"path": path, "point_size": size})).contains("point_size"));
    }
}

#[test]
fn too_many_layer_values_go_to_other() {
    let mut s = rdn();
    // 70 values, the 62 from v08 on twice each, and one feature without the property.
    let mut features: Vec<Value> = Vec::new();
    for i in 0..70 {
        for k in 0..if i < 8 { 1 } else { 2 } {
            let p = json!([EAST + f64::from(i), NORTH + f64::from(k)]);
            features.push(feature(json!({"v": format!("v{i:02}")}), "Point", p));
        }
    }
    features.push(feature(json!({"w": 1}), "Point", json!([EAST, NORTH + 9.0])));
    let path = write("many", "m.geojson", collection(Some("EPSG:7791"), features));
    let r = run(&mut s, "import_cad", json!({"path": path, "layer_by": "v", "name": "a"}));
    let layers = |s: &Session, r: &Value| -> Vec<String> { import(s, r).2.dxf().layers.iter().map(|l| l.name.clone()).collect() };
    let names = layers(&s, &r);
    assert_eq!(
        (names.len(), names[0].as_str(), names[61].as_str(), names[62].as_str(), names[63].as_str()),
        (64, "v08", "v69", "_other", "_none")
    );
    let on = |name: &str| import(&s, &r).2.dxf().entities.iter().filter(|e| e.layer == name && matches!(e.shape, Shape::Point(_))).count();
    assert_eq!((on("_other"), on("_none"), on("v08")), (8, 1, 2));
    assert!(notes(&r).contains("the other 8 went to `_other`"), "{r}");
    let again = run(&mut s, "import_cad", json!({"path": path, "layer_by": "v", "name": "b"}));
    assert_eq!(layers(&s, &again), names, "the same layers each time");
    let e = fails(&mut s, "import_cad", json!({"path": path, "layer_by": "colour", "name": "c"}));
    assert!(e.contains("no feature has a property `colour`; they have: v, w"), "{e}");
}

#[test]
fn text_from_the_file_cannot_inject_dxf() {
    let mut s = rdn();
    let bad = "A\n0\nLINE\r\n8\\U+000A\u{7}\u{85}B\\P";
    let clean = "A 0 LINE  8/U+000A  B/P";
    let text = collection(Some("EPSG:7791"), vec![feature(json!({"k": bad}), "Point", json!([EAST, NORTH]))]);
    let p =
        json!({"path": write("inject", "p.geojson", &text), "layer_by": "k", "source": bad, "licence": bad, "date": bad, "point_size": 0});
    let r = run(&mut s, "import_cad", p);
    let (_, _, cad) = import(&s, &r);
    assert_eq!((cad.dxf().entities.len(), cad.dxf().layers.len(), cad.dxf().layers[0].name.as_str()), (1, 1, clean));
    let h = Header::read(cad.head()).unwrap();
    assert_eq!((h.source.as_deref(), h.licence.as_deref(), h.date.as_deref()), (Some(clean), Some(clean), Some(clean)));
    assert_eq!((h.layer_by.as_deref(), h.source_crs, h.target_crs, h.converted), (Some("k"), 7791, 7791, false));
    assert_eq!((r["map"]["source"].as_str(), r["map"]["licence"].as_str()), (Some(clean), Some(clean)));
    // A layer named after a file whose name breaks lines (not every system lets one).
    #[cfg(unix)]
    {
        let r = run(&mut s, "import_cad", json!({"path": write("inject", "q\n0\nLINE.geojson", &text), "point_size": 0}));
        let (_, _, cad) = import(&s, &r);
        assert_eq!((cad.dxf().entities.len(), cad.dxf().layers[0].name.as_str()), (1, "q 0 LINE"));
    }
    // The longest of everything still leaves the header whole.
    let long = "\"é".repeat(128);
    let p = json!({"path": write("inject", "long.geojson", &text), "source": long, "licence": long, "date": long});
    let r = run(&mut s, "import_cad", p);
    assert_eq!(Header::read(import(&s, &r).2.head()).unwrap().date, Some(long));
}

// ---------- what it takes ----------

#[test]
fn a_misspelled_or_unfit_parameter_is_refused() {
    let mut s = rdn();
    let path = write("params", "p.geojson", parcels(Some("EPSG:7791")));
    for (key, value, says) in [
        ("reprojct", json!(true), "`reprojct` isn't one of its parameters"),
        ("link", json!(true), "can't be linked yet"),
        ("units", json!("m"), "`units` isn't for a map file"),
        ("scale", json!(2), "`scale` isn't for a map file"),
        ("at", json!([0, 0]), "`at` isn't for a map file"),
        ("angle", json!(5), "`angle` isn't for a map file"),
        ("acquire", json!(true), "`acquire` isn't for a map file"),
        ("position", json!("center"), "`position` isn't for a map file"),
        ("source", json!("x".repeat(257)), "`source` must be text"),
    ] {
        let mut p = json!({"path": path});
        p[key] = value;
        let e = fails(&mut s, "import_cad", p);
        assert!(e.contains(says), "{key}: {e}");
    }
    run(&mut s, "import_cad", json!({"path": path, "position": "shared"}));
    let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n10\n0\nENDSEC\n0\nEOF\n";
    let path = write("params", "d.dxf", dxf);
    for (key, value) in [
        ("crs", json!(7791)),
        ("layer_by", json!("k")),
        ("point_size", json!(5)),
        ("source", json!("x")),
        ("licence", json!("x")),
        ("date", json!("x")),
    ] {
        let mut p = json!({"path": path});
        p[key] = value;
        let e = fails(&mut s, "import_cad", p.clone());
        assert!(e.contains(&format!("`{key}` is for a map file")), "{key}: {e}");
    }
    // A drawing takes what it always has, a key this doesn't know with it.
    run(&mut s, "import_cad", json!({"path": path, "reprojct": true}));
    assert!(fails(&mut s, "import_cad", json!({"cad": "d", "crs": 7791})).contains("is for a map file"));
}

#[test]
fn a_title_block_and_reload_cad_still_refuse_a_geojson() {
    let mut s = rdn();
    let path = write("refuse", "p.geojson", parcels(Some("EPSG:7791")));
    run(&mut s, "import_cad", json!({"path": path}));
    let e = fails(&mut s, "reload_cad", json!({"cad": "p", "path": path}));
    assert!(e.contains("isn't a CAD drawing"), "{e}");
    let e = fails(&mut s, "title_block", json!({"name": "T", "path": path}));
    assert!(e.contains("isn't a CAD drawing"), "{e}");
}

#[test]
fn placing_a_held_map_drawing_again_uses_shared_coordinates() {
    let mut s = rdn();
    let r = run(
        &mut s,
        "import_cad",
        json!({"path": write("again", "p.geojson", parcels(Some("EPSG:7791"))), "source": "Survey", "layer_by": "use"}),
    );
    let first = points(&s, &r);
    let level = s.model.levels()[1].0;
    let r = run(&mut s, "import_cad", json!({"cad": "p", "level": level, "colors": "black"}));
    assert_eq!(points(&s, &r), first, "where its coordinates put it, not at the origin");
    assert_eq!((r["map"]["source"].as_str(), r["map"]["file_crs"]["code"].as_u64()), (Some("Survey"), Some(7791)), "{r}");
    for (p, says) in [
        (json!({"cad": "p", "position": "center"}), "`position` isn't for a map file"),
        (json!({"cad": "p", "at": [0, 0]}), "`at` isn't for a map file"),
        (json!({"cad": "p", "crs": 7792}), "bring the file in again"),
        (json!({"cad": "p", "reprojct": 1}), "`reprojct` isn't one"),
    ] {
        let e = fails(&mut s, "import_cad", p.clone());
        assert!(e.contains(says), "{p}: {e}");
    }
    // The same grid by another name takes it; another system doesn't, nor none.
    run(&mut s, "georeference", json!({"crs": "EPSG:32632"}));
    let r = run(&mut s, "import_cad", json!({"cad": "p"}));
    assert!(r["map"]["site_crs"]["code"] == 32632 && notes(&r).contains("nothing was corrected"), "{r}");
    run(&mut s, "georeference", json!({"crs": "EPSG:7792"}));
    let e = fails(&mut s, "import_cad", json!({"cad": "p"}));
    assert!(e.contains("drawing `p` was made for EPSG:7791 and the project is now in EPSG:7792: bring its file in again"), "{e}");
    run(&mut s, "georeference", json!({"crs": ""}));
    assert!(fails(&mut s, "import_cad", json!({"cad": "p"})).contains("no map system"));
}

#[test]
fn the_provenance_line_reads_back() {
    let mut s = rdn();
    let r = run(
        &mut s,
        "import_cad",
        json!({"path": write("line", "p.geojson", parcels(Some("EPSG:25832"))), "licence": "CC0", "date": "2026-01"}),
    );
    let header = Header::read(import(&s, &r).2.head()).unwrap();
    assert_eq!((header.file.as_str(), header.source_crs, header.licence.as_deref()), ("p.geojson", 25832, Some("CC0")));
    let project = dir("line").join("project.bimcraft");
    run(&mut s, "save", json!({"path": project}));
    let mut t = Session::new();
    run(&mut t, "open", json!({"path": project}));
    assert_eq!(Header::read(t.model.cads["p"].head()), Some(header));
    run(&mut t, "import_cad", json!({"cad": "p"}));
    // A damaged one is a comment like any other: the drawing is an ordinary one.
    let whole = {
        let text = Header { file: "x".into(), source_crs: 1, target_crs: 2, ..Header::default() }.write();
        text + "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n10\n0\nENDSEC\n0\nEOF\n"
    };
    assert!(Header::read(whole.as_bytes()).is_some());
    for (from, to) in [("GIS 1", "GIS 9"), ("source_crs", "crs"), ("{", "{{"), ("\"target_crs\":2", "\"target_crs\":-2"), ("999", "998")] {
        let text = whole.replacen(from, to, 1);
        assert_eq!(Header::read(text.as_bytes()), None, "{to}");
        let r = run(&mut t, "import_cad", json!({"path": write("line", "d.dxf", text), "name": to}));
        assert!(r.get("map").is_none(), "{r}");
        run(&mut t, "import_cad", json!({"cad": to, "at": [5, 5]}));
    }
    for head in [&b""[..], b"999", b"999\n", b"999\n\xff\xfe\n", b"\n\n"] {
        assert_eq!(Header::read(head), None);
    }
}

#[test]
fn format_is_unchanged() {
    let mut s = rdn();
    let before = serde_json::from_str::<Value>(&s.model.to_json().unwrap()).unwrap();
    let r = run(&mut s, "import_cad", json!({"path": write("format", "p.geojson", parcels(Some("EPSG:7791"))), "layer_by": "use"}));
    let after = serde_json::from_str::<Value>(&s.model.to_json().unwrap()).unwrap();
    assert_eq!(before["format"], after["format"]);
    // What a file holds of it is what it holds of any drawing.
    let keys: Vec<&String> = after["cads"].as_object().unwrap().values().next().unwrap().as_object().unwrap().keys().collect();
    assert_eq!(keys, ["dxf", "source"]);
    let held = after["cads"].as_object().unwrap().values().next().unwrap();
    let bytes = crate::cloud::inflate_of("a drawing", held["dxf"].as_str().unwrap(), 1 << 20).unwrap();
    let alone = crate::dxf::read(&bytes).unwrap();
    assert_eq!((alone.entities.len(), alone.scale, alone.version.as_str()), (3, Some(1000.0), "AC1021"));
    assert_eq!(&alone.entities, &import(&s, &r).2.dxf().entities);
    assert!(alone.left_out.is_empty());
}

#[test]
fn one_undo_takes_back_drawing_and_element() {
    let mut s = rdn();
    let r = run(&mut s, "import_cad", json!({"path": write("undo", "p.geojson", parcels(Some("EPSG:7791")))}));
    run(&mut s, "undo", json!({}));
    assert!(s.model.cads.is_empty() && s.model.elements.get(r["id"].as_u64().unwrap()).is_none());
    assert_eq!(s.model.site().crs, "EPSG:7791", "and nothing more");
}

// ---------- hostile files ----------

#[test]
fn hostile_files_never_panic() {
    let mut s = rdn();
    let line = |c: Value| feature(json!({}), "LineString", c).to_string();
    let nested = |deep: usize| {
        let inner = json!({"type": "Point", "coordinates": [9.0, 45.0]});
        (0..deep).fold(inner, |g, _| json!({"type": "GeometryCollection", "geometries": [g]})).to_string()
    };
    let crowd = |n: usize| {
        let one = r#"{"type":"Feature","properties":null,"geometry":{"type":"Point","coordinates":[9,45]}}"#;
        format!(r#"{{"type":"FeatureCollection","features":[{}]}}"#, vec![one; n].join(","))
    };
    let long = |n: usize| {
        let points: Vec<String> = (0..n).map(|i| format!("[9.{:03},45]", i % 1000)).collect();
        format!(r#"{{"type":"LineString","coordinates":[{}]}}"#, points.join(","))
    };
    let marks = |n: usize| format!(r#"{{"type":"MultiPoint","coordinates":[{}]}}"#, vec!["[9,45]"; n].join(","));
    let whole = parcels(Some("EPSG:7791"));
    let deep = format!(r#"{{"type":"Polygon","coordinates":{}{}}}"#, "[".repeat(10_000), "]".repeat(10_000));
    for (what, text, says) in [
        ("cut", whole[..whole.len() / 2].to_string(), "isn't JSON"),
        ("empty", String::new(), "isn't JSON"),
        ("a list", "[]".into(), "isn't GeoJSON"),
        ("no type", "{}".into(), "isn't GeoJSON"),
        ("another JSON", r#"{"type":"Topology"}"#.into(), "`Topology` isn't a GeoJSON geometry"),
        ("unknown geometry", r#"{"type":"Circle","coordinates":[1,2]}"#.into(), "`Circle` isn't a GeoJSON geometry"),
        ("features no list", r#"{"type":"FeatureCollection","features":5}"#.into(), "`features` isn't a list"),
        ("a feature no object", r#"{"type":"FeatureCollection","features":[5]}"#.into(), "feature 1"),
        (
            "a geometry as a feature",
            r#"{"type":"FeatureCollection","features":[{"type":"Point","coordinates":[1,2]}]}"#.into(),
            "feature 1",
        ),
        ("no features", r#"{"type":"FeatureCollection","features":[]}"#.into(), "nothing to draw"),
        ("no geometry", feature(json!({}), "LineString", json!([])).to_string(), "nothing to draw"),
        ("one point", line(json!([[1, 2]])), "nothing to draw"),
        ("one place", line(json!([[1, 2, 3], [1, 2, 4]])), "nothing to draw"),
        ("words", line(json!([["a", "b"], [1, 2]])), "a position"),
        ("half a position", line(json!([[1], [1, 2]])), "a position"),
        ("a null height", line(json!([[1, 2, null], [1, 3, 4]])), "a position"),
        ("numbers for points", line(json!([1, 2])), "a position"),
        ("an object", line(json!({"a": 1})), "`coordinates` isn't a list"),
        ("huge", line(json!([[1e308, 2], [1, -1e308]])), "past what a drawing holds"),
        ("past any number", r#"{"type":"Point","coordinates":[1e999,2]}"#.into(), "isn't JSON"),
        ("deep", deep, "isn't JSON"),
        ("collections", nested(9), "nested more than 8"),
        ("properties", r#"{"type":"Feature","properties":[1],"geometry":null}"#.into(), "`properties` isn't an object"),
        ("too many features", crowd(MAX_FEATURES + 1), "more than 50000 features"),
        ("too many circles", marks(MAX_MARKS + 1), "or give `point_size` 0"),
        ("too many points", long(MAX_POINTS + 1), "points; clip it to the site"),
        ("off the Earth", collection(Some("EPSG:4326"), vec![feature(json!({}), "Point", json!([500.0, 45.0]))]), "longitude"),
        ("a pole on the wrong grid", line(json!([[-171.0, 0.0], [99.0, 0.0]])), ""),
    ] {
        let e = fails(&mut s, "import_cad", json!({"path": write("hostile", "h.geojson", text)}));
        assert!(e.contains(says), "{what}: {e}");
        assert!(e.len() < 2000, "{what}");
    }
    let e = fails(&mut s, "import_cad", json!({"path": write("hostile", "h.geojson", b"\xff\xfe{}")}));
    assert!(e.contains("UTF-8"), "{e}");
    let e = fails(&mut s, "import_cad", json!({"path": write("hostile", "h.geojson", vec![b' '; (32 << 20) + 1])}));
    assert!(e.contains("clip it to the site"), "{e}");
    assert!(s.execute("import_cad", &json!({"path": dir("hostile").join("none.geojson")})).is_err());
    assert!(s.execute("import_cad", &json!({"path": dir("hostile").join("folder.geojson/..")})).is_err());
    // Points past the circles' cap come in without them.
    let r = run(&mut s, "import_cad", json!({"path": write("hostile", "marks.geojson", marks(MAX_MARKS + 1)), "point_size": 0}));
    assert_eq!(r["entities"], MAX_MARKS + 1);
    // Eight deep is taken, and a ring its file leaves open is drawn closed and counted.
    run(&mut s, "import_cad", json!({"path": write("hostile", "eight.geojson", nested(8))}));
    let open = feature(json!({}), "Polygon", json!([[[9.0, 45.0], [9.001, 45.0], [9.0, 45.001]]])).to_string();
    let r = run(&mut s, "import_cad", json!({"path": write("hostile", "open.geojson", open)}));
    assert_eq!(points(&s, &r).len(), 3);
    assert_eq!(r["map"]["left_out"], json!({"the end of a ring left open (drawn closed)": 1}));
}

#[test]
fn a_grid_that_counts_west_and_south_is_refused_not_drawn_turned() {
    let mut s = site(2053, 100_000.0, 2_900_000.0);
    let line = collection(None, vec![feature(json!({}), "LineString", json!([[28.0, -26.2], [28.001, -26.2]]))]);
    let e = fails(&mut s, "import_cad", json!({"path": write("axes", "l.geojson", line)}));
    assert!(e.contains("EPSG:2053 (") && e.contains("counts west and south"), "{e}");
}

#[test]
fn a_system_named_inside_the_file_is_read() {
    let mut s = rdn();
    let named = |code: u32, x: f64, y: f64| {
        let mut f = feature(json!({}), "Point", json!([x, y]));
        f["geometry"]["crs"] = json!({"type": "name", "properties": {"name": format!("EPSG:{code}")}});
        f
    };
    // Degrees on another frame, as PostGIS writes them: not taken for WGS 84's.
    let e = fails(&mut s, "import_cad", json!({"path": write("inside", "mm.geojson", collection(None, vec![named(4265, 9.0, 45.0)]))}));
    assert!(e.contains("EPSG:4265 (Monte Mario)"), "{e}");
    let r = run(&mut s, "import_cad", json!({"path": write("inside", "own.geojson", collection(None, vec![named(7791, EAST, NORTH)]))}));
    assert_eq!(r["map"]["file_crs"]["code"], 7791, "{r}");
    // Two systems in one file, or one against the file's own: neither is believed.
    for (top, inside) in
        [(None, vec![named(7791, EAST, NORTH), named(3003, EAST, NORTH)]), (Some("EPSG:3003"), vec![named(7791, EAST, NORTH)])]
    {
        let e = fails(&mut s, "import_cad", json!({"path": write("inside", "two.geojson", collection(top, inside))}));
        assert!(e.contains("doesn't say what map system"), "{e}");
    }
}

#[test]
fn heights_are_metres_whatever_the_grid_s_scale() {
    let mut s = placed(json!({"crs": "EPSG:7791", "eastings": EAST * 1000.0, "northings": NORTH * 1000.0, "scale": 0.9996}));
    let q = |x: f64, y: f64| json!([EAST + x, NORTH + y, 500.0]);
    let text = collection(Some("EPSG:7791"), vec![feature(json!({}), "LineString", json!([q(0.0, 0.0), q(20.0, 0.0), q(20.0, 20.0)]))]);
    let r = run(&mut s, "import_cad", json!({"path": write("rise", "c.geojson", text)}));
    assert_eq!(r["elevations"]["max"], 500_000.0, "{r}");
    let (id, ..) = import(&s, &r);
    let z = run(&mut s, "cad_query", json!({"id": id, "at": [10000, 0]}))["z"].clone();
    assert_eq!(z, 500_000.0);
    let (_, lines) = crate::site::import::cad_data(&s.model, id, &[]).unwrap();
    assert!(lines.iter().flat_map(|l| &l.z).all(|z| *z == 500_000.0));
}

#[test]
fn the_reply_says_how_the_frames_were_joined() {
    // Another realisation, taken as one; a frame the dataset gives no shift for; WGS 84 to its own zone, nothing to say.
    for (code, lon, lat, north, words) in
        [(7791, 9.0, 45.0, NORTH, "taken as one"), (2381, 108.0, 34.0, 3_763_700.0, "hundreds of metres"), (32632, 9.0, 45.0, NORTH, "")]
    {
        let mut s = site(code, EAST, north);
        let r = run(
            &mut s,
            "import_cad",
            json!({"path": write("frames", "p.geojson", feature(json!({}), "Point", json!([lon, lat])).to_string())}),
        );
        let n = notes(&r);
        assert!(n.contains("were converted to") && n.contains(words) && (!words.is_empty() || !n.contains("frame")), "{code}: {n}");
    }
}

#[test]
fn a_drawing_is_stopped_as_it_is_written_not_after() {
    use crate::gis::{Layers, drawing, geojson};
    let pts: Vec<[f64; 2]> = (0..20_000).map(|i| [f64::from(i), 0.0]).collect();
    let text = feature(json!({}), "LineString", json!(pts)).to_string();
    let data = geojson::read(&text, None, &crate::memory::Budget::none()).unwrap();
    let largest = std::cell::Cell::new(0);
    let room = |bytes: usize| {
        largest.set(bytes);
        if bytes > 50_000 { Err("too large".to_string()) } else { Ok(()) }
    };
    let e = drawing::dxf(&data, &Layers::one(&data, "l"), &Header::default(), |p| Ok((p.x, p.y)), 0.0, room).unwrap_err();
    assert!(e.contains("too large") && largest.get() < 100_000, "{e} at {}", largest.get());
}
