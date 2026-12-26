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

pub(crate) fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

/// The error a command is refused with, the model as it was.
pub(crate) fn fails(s: &mut Session, id: &str, p: Value) -> String {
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

pub(crate) fn write(test: &str, name: &str, text: impl AsRef<[u8]>) -> String {
    let path = dir(test).join(name);
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

/// A project on `code`, its origin at `east`, `north` (metres).
fn site(code: u32, east: f64, north: f64) -> Session {
    placed(json!({"crs": format!("EPSG:{code}"), "eastings": east * 1000.0, "northings": north * 1000.0}))
}

pub(crate) fn placed(georeference: Value) -> Session {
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

pub(crate) fn feature(properties: Value, kind: &str, coordinates: Value) -> Value {
    json!({"type": "Feature", "properties": properties, "geometry": {"type": kind, "coordinates": coordinates}})
}

/// A collection in the system `crs` names (none for one that names none).
pub(crate) fn collection(crs: Option<&str>, features: Vec<Value>) -> String {
    let mut c = json!({"type": "FeatureCollection", "features": features});
    if let Some(name) = crs {
        c["crs"] = json!({"type": "name", "properties": {"name": name}});
    }
    c.to_string()
}

/// A square of `side` from `x`, `y`, closed as GeoJSON closes a ring.
pub(crate) fn square(x: f64, y: f64, side: f64) -> Value {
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

pub(crate) fn notes(r: &Value) -> String {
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

// ---------- Shapefiles, built byte by byte ----------

/// A .shp of shape type `kind` whose records hold `contents`, numbered from 1.
pub(crate) fn shp(kind: u32, contents: &[Vec<u8>]) -> Vec<u8> {
    let mut records = Vec::new();
    for (i, c) in contents.iter().enumerate() {
        records.extend((i as u32 + 1).to_be_bytes());
        records.extend((c.len() as u32 / 2).to_be_bytes());
        records.extend(c);
    }
    let mut out = 9994u32.to_be_bytes().to_vec();
    out.extend([0; 20]);
    out.extend(((100 + records.len()) as u32 / 2).to_be_bytes());
    out.extend(1000u32.to_le_bytes());
    out.extend(kind.to_le_bytes());
    out.extend([0; 64]);
    out.extend(records);
    out
}

fn doubles(values: &[f64]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// A point's content: `rest` is its z, its m, or both.
fn shp_point(kind: u32, x: f64, y: f64, rest: &[f64]) -> Vec<u8> {
    [kind.to_le_bytes().to_vec(), doubles(&[x, y]), doubles(rest)].concat()
}

/// The content of a multipoint (no parts), a polyline or a polygon: `blocks` are its z and m, each headed by its range.
pub(crate) fn shp_parts(kind: u32, parts: Option<&[u32]>, pts: &[[f64; 2]], blocks: &[&[f64]]) -> Vec<u8> {
    let mut out = kind.to_le_bytes().to_vec();
    out.extend([0; 32]);
    if let Some(parts) = parts {
        out.extend((parts.len() as u32).to_le_bytes());
    }
    out.extend((pts.len() as u32).to_le_bytes());
    out.extend(parts.unwrap_or_default().iter().flat_map(|p| p.to_le_bytes()));
    out.extend(pts.iter().flat_map(|p| doubles(p)));
    for b in blocks {
        out.extend(doubles(&[0.0, 0.0]));
        out.extend(doubles(b));
    }
    out
}

const SHP_NULL: [u8; 4] = [0; 4];

/// A .dbf of `fields` (name, type, length, decimals) and `rows`, each whether it is deleted and its values, padded to length.
pub(crate) fn dbf(language: u8, fields: &[(&[u8], u8, u8, u8)], rows: &[(bool, &[&[u8]])]) -> Vec<u8> {
    let mut out = vec![3, 126, 1, 1];
    let wide = 1 + fields.iter().map(|f| u16::from(f.2)).sum::<u16>();
    out.extend((rows.len() as u32).to_le_bytes());
    out.extend((33 + 32 * fields.len() as u16).to_le_bytes());
    out.extend(wide.to_le_bytes());
    out.extend([0; 17]);
    out.extend([language, 0, 0]);
    for (name, kind, len, decimals) in fields {
        let mut f = [0; 32];
        f[..name.len()].copy_from_slice(name);
        (f[11], f[16], f[17]) = (*kind, *len, *decimals);
        out.extend(f);
    }
    out.push(13);
    for (deleted, values) in rows {
        out.push(if *deleted { b'*' } else { b' ' });
        for (v, f) in values.iter().zip(fields) {
            let mut v = v.to_vec();
            v.resize(f.2.into(), b' ');
            out.extend(v);
        }
    }
    out.push(26);
    out
}

/// A table of one text field `k`, a row for each value.
fn names(language: u8, values: &[&[u8]]) -> Vec<u8> {
    let cells: Vec<[&[u8]; 1]> = values.iter().map(|v| [*v]).collect();
    let rows: Vec<(bool, &[&[u8]])> = cells.iter().map(|c| (false, &c[..])).collect();
    dbf(language, &[(b"k", b'C', 20, 0)], &rows)
}

/// The path of a Shapefile of `files`: its extensions and their bytes, all in a folder of their own.
fn shapefile(test: &str, files: &[(&str, &[u8])]) -> String {
    let test = format!("shp-{test}");
    let _ = std::fs::remove_dir_all(dir(&test));
    let paths: Vec<String> = files.iter().map(|(ext, bytes)| write(&test, &format!("plots.{ext}"), bytes)).collect();
    paths[0].clone()
}

/// UTM zone `zone` north on RDN2008 as ESRI's programs write a .prj.
fn esri(zone: u32) -> String {
    format!(
        "PROJCS[\"RDN2008_UTM_Zone_{zone}N\",GEOGCS[\"GCS_RDN2008\",DATUM[\"D_Rete_Dinamica_Nazionale_2008\",SPHEROID[\"GRS_1980\",\
         6378137.0,298.257222101]],PRIMEM[\"Greenwich\",0.0],UNIT[\"Degree\",0.0174532925199433]],PROJECTION[\"Transverse_Mercator\"],\
         PARAMETER[\"False_Easting\",500000.0],PARAMETER[\"False_Northing\",0.0],PARAMETER[\"Central_Meridian\",{}.0],\
         PARAMETER[\"Scale_Factor\",0.9996],PARAMETER[\"Latitude_Of_Origin\",0.0],UNIT[\"Meter\",1.0]]",
        zone * 6 - 183
    )
}

/// The same as OGC spells it, without the authorities, or with the parts' but not the whole's.
fn ogc(zone: u32, authority: &str) -> String {
    format!(
        "PROJCS[\"RDN2008 / UTM zone {zone}N\",\n  GEOGCS[\"RDN2008\",DATUM[\"Rete_Dinamica_Nazionale_2008\",SPHEROID[\"GRS 1980\",6378137,\
         298.257222101,AUTHORITY[\"EPSG\",\"7019\"]],AUTHORITY[\"EPSG\",\"1132\"]],PRIMEM[\"Greenwich\",0],\
         UNIT[\"degree\",0.0174532925199433],AUTHORITY[\"EPSG\",\"6706\"]],PROJECTION[\"Transverse_Mercator\"],\
         PARAMETER[\"latitude_of_origin\",0],PARAMETER[\"central_meridian\",{}],PARAMETER[\"scale_factor\",0.9996],\
         PARAMETER[\"false_easting\",500000],PARAMETER[\"false_northing\",0],UNIT[\"metre\",1,AUTHORITY[\"EPSG\",\"9001\"]],\
         AXIS[\"Easting\",EAST],AXIS[\"Northing\",NORTH]{authority}]",
        zone * 6 - 183
    )
}

/// A Shapefile of one point of the invented site.
fn one_point() -> Vec<u8> {
    shp(1, &[shp_point(1, EAST + 1.0, NORTH + 2.0, &[])])
}

fn layer_names(s: &Session, r: &Value) -> Vec<String> {
    import(s, r).2.dxf().layers.iter().map(|l| l.name.clone()).collect()
}

/// What is drawn on `layer`, a word for each entity: a line's or a ring's number of points.
fn on_layer(s: &Session, r: &Value, layer: &str) -> String {
    let word = |sh: &Shape| match sh {
        Shape::Polyline { pts, closed } => format!("{}{}", if *closed { "ring" } else { "line" }, pts.len()),
        sh => crate::cad::kind(sh).to_string(),
    };
    let all = &import(s, r).2.dxf().entities;
    all.iter().filter(|e| e.layer == layer).map(|e| word(&e.shape)).collect::<Vec<_>>().join(" ")
}

#[test]
fn every_shape_type_is_read_plain_with_m_and_with_z() {
    let at = |x: f64, y: f64| [EAST + x, NORTH + y];
    let pts =
        [at(0.0, 0.0), at(9.0, 0.0), at(9.0, 5.0), at(0.0, 5.0), at(0.0, 0.0), at(1.0, 1.0), at(1.0, 2.0), at(2.0, 1.0), at(1.0, 1.0)];
    let z: Vec<f64> = (0..9).map(|i| 100.0 + f64::from(i)).collect();
    // A measure of "no data" is one below -1e38: a measure is never read.
    let m = [-1e39; 9];
    let none: &[&[f64]] = &[];
    let line = Some(&[0, 5][..]);
    for (kind, content, drawn, heights) in [
        (1, shp_point(1, pts[1][0], pts[1][1], &[]), "point circle", None),
        (21, shp_point(21, pts[1][0], pts[1][1], &[-1e39]), "point circle", None),
        (11, shp_point(11, pts[1][0], pts[1][1], &[7.5, -1e39]), "point circle", Some((7.5, 7.5))),
        (11, shp_point(11, pts[1][0], pts[1][1], &[7.5]), "point circle", Some((7.5, 7.5))),
        (8, shp_parts(8, None, &pts[..2], none), "point circle point circle", None),
        (28, shp_parts(28, None, &pts[..2], &[&m[..2]]), "point circle point circle", None),
        (18, shp_parts(18, None, &pts[..2], &[&z[..2], &m[..2]]), "point circle point circle", Some((100.0, 101.0))),
        (18, shp_parts(18, None, &pts[..2], &[&z[..2]]), "point circle point circle", Some((100.0, 101.0))),
        (3, shp_parts(3, line, &pts, none), "line5 line4", None),
        (23, shp_parts(23, line, &pts, &[&m]), "line5 line4", None),
        (23, shp_parts(23, line, &pts, none), "line5 line4", None),
        (13, shp_parts(13, line, &pts, &[&z, &m]), "line5 line4", Some((100.0, 108.0))),
        (13, shp_parts(13, line, &pts, &[&z]), "line5 line4", Some((100.0, 108.0))),
        (5, shp_parts(5, line, &pts, none), "ring4 ring3", None),
        (25, shp_parts(25, line, &pts, &[&m]), "ring4 ring3", None),
        // The point that closes a ring goes, its height with it.
        (15, shp_parts(15, line, &pts, &[&z, &m]), "ring4 ring3", Some((100.0, 107.0))),
        (15, shp_parts(15, line, &pts, &[&z]), "ring4 ring3", Some((100.0, 107.0))),
    ] {
        let mut s = rdn();
        let path = shapefile("types", &[("shp", &shp(kind, &[content])), ("prj", esri(32).as_bytes())]);
        let r = run(&mut s, "import_cad", json!({"path": path, "name": "a"}));
        assert_eq!(on_layer(&s, &r, "a"), drawn, "{kind}");
        let e = &r["elevations"];
        assert_eq!(e["min"].as_f64().zip(e["max"].as_f64()), heights.map(|(a, b)| (a * 1000.0, b * 1000.0)), "{kind}: {r}");
        let first = points(&s, &r)[0];
        let w = if drawn == "point circle" { P2(9000.0, 0.0) } else { P2(0.0, 0.0) };
        assert!(first.dist(w) < 0.01, "{kind}: {first:?}");
        assert!(r["map"]["left_out"].as_object().unwrap().is_empty(), "{kind}: {r}");
    }
}

#[test]
fn a_shapefile_and_a_geojson_of_the_same_things_give_the_same_drawing() {
    let at = |x: f64, y: f64, z: f64| [EAST + x, NORTH + y, z];
    let outer = [at(0.0, 0.0, 5.0), at(0.0, 20.0, 5.0), at(20.0, 20.0, 5.0), at(20.0, 0.0, 5.0), at(0.0, 0.0, 5.0)];
    let hole = [at(2.0, 2.0, 5.0), at(4.0, 2.0, 5.0), at(4.0, 4.0, 5.0), at(2.0, 2.0, 5.0)];
    let island = [at(30.0, 0.0, 6.0), at(30.0, 9.0, 7.0), at(39.0, 0.0, 8.0), at(30.0, 0.0, 6.0)];
    let content = |kind: u32, parts: &[&[[f64; 3]]]| {
        let all: Vec<[f64; 3]> = parts.concat();
        let starts: Vec<u32> = parts
            .iter()
            .scan(0, |n, p| {
                let at = *n;
                *n += p.len() as u32;
                Some(at)
            })
            .collect();
        let (xy, z): (Vec<[f64; 2]>, Vec<f64>) = all.iter().map(|p| ([p[0], p[1]], p[2])).unzip();
        shp_parts(kind, Some(&starts), &xy, &[&z])
    };
    let table = |rows: &[[&[u8]; 4]]| {
        let rows: Vec<(bool, &[&[u8]])> = rows.iter().map(|r| (false, &r[..])).collect();
        dbf(0x57, &[(b"use", b'C', 10, 0), (b"floors", b'N', 6, 0), (b"area", b'N', 9, 2), (b"listed", b'L', 1, 0)], &rows)
    };
    let shapes = shp(15, &[content(15, &[&outer, &hole, &island]), content(15, &[&island]), SHP_NULL.to_vec()]);
    let rows = table(&[[b"housing", b"     3", b"   120.50", b"T"], [b"park", b"     0", b"     5.00", b"F"], [b"park", b"", b"", b"?"]]);
    let path = shapefile("same", &[("shp", &shapes), ("dbf", &rows), ("prj", esri(32).as_bytes())]);
    let props =
        |using: &str, floors: Value, area: Value, listed: Value| json!({"use": using, "floors": floors, "area": area, "listed": listed});
    let text = collection(
        Some("EPSG:7791"),
        vec![
            feature(props("housing", json!(3), json!(120.5), json!(true)), "MultiPolygon", json!([[outer, hole], [island]])),
            feature(props("park", json!(0), json!(5.0), json!(false)), "Polygon", json!([island])),
            json!({"type": "Feature", "properties": props("park", json!(null), json!(null), json!(null)), "geometry": null}),
        ],
    );
    let other = write("same", "plots.geojson", text);
    for by in [None, Some("use"), Some("floors"), Some("area"), Some("listed")] {
        let mut s = rdn();
        let a = run(&mut s, "import_cad", json!({"path": path, "layer_by": by, "name": "m"}));
        let mut t = rdn();
        let b = run(&mut t, "import_cad", json!({"path": other, "layer_by": by, "name": "m"}));
        let (x, y) = (import(&s, &a).2.dxf(), import(&t, &b).2.dxf());
        assert_eq!((&x.entities, &x.layers), (&y.entities, &y.layers), "{by:?}");
        assert_eq!(points(&s, &a), points(&t, &b));
        for key in ["features", "fields", "left_out", "file_crs", "converted", "heights"] {
            assert_eq!(a["map"][key], b["map"][key], "{by:?} {key}");
        }
    }
}

#[test]
fn degrees_in_a_shapefile_are_projected() {
    let mut s = rdn();
    for (name, datum, spheroid, code) in [
        ("GCS_WGS_1984", "D_WGS_1984", "\"WGS_1984\",6378137.0,298.257223563", 4326),
        ("WGS 84", "WGS_1984", "\"WGS 84\",6378137,298.257223563", 4326),
        ("GCS_ETRS_1989", "D_ETRS_1989", "\"GRS_1980\",6378137.0,298.257222101", 4258),
        ("GCS_RDN2008", "D_Rete_Dinamica_Nazionale_2008", "\"GRS_1980\",6378137.0,298.257222101", 6706),
        ("GCS_North_American_1983", "D_North_American_1983", "\"GRS_1980\",6378137.0,298.257222101", 4269),
        ("GCS_Monte_Mario", "D_Monte_Mario", "\"International_1924\",6378388.0,297.0", 4265),
    ] {
        let prj = format!(
            "GEOGCS[\"{name}\",DATUM[\"{datum}\",SPHEROID[{spheroid}]],PRIMEM[\"Greenwich\",0.0],UNIT[\"Degree\",0.0174532925199433]]"
        );
        let path = shapefile("degrees", &[("shp", &shp(1, &[shp_point(1, 9.0, 45.0, &[])])), ("prj", prj.as_bytes())]);
        // Known, and on frames whose degrees aren't WGS 84's.
        if let Some(name) = [(4265, "Monte Mario"), (4269, "NAD83")].iter().find(|k| k.0 == code).map(|k| k.1) {
            let e = fails(&mut s, "import_cad", json!({"path": path}));
            assert!(e.contains(&format!("it is in EPSG:{code} ({name})")), "{e}");
            continue;
        }
        let r = run(&mut s, "import_cad", json!({"path": path}));
        assert_eq!((r["map"]["file_crs"]["code"].as_u64(), r["map"]["converted"].as_bool()), (Some(code), Some(true)), "{name}: {r}");
        assert!(points(&s, &r)[0].dist(P2(0.0, 400.226_552)) < 1.0, "{name}");
        run(&mut s, "undo", json!({}));
    }
}

#[test]
fn a_prj_is_recognised_in_both_spellings() {
    for (zone, code) in [(32, 7791), (33, 7792), (34, 7793)] {
        let own = format!(",AUTHORITY[\"EPSG\",\"{code}\"]");
        let raised =
            format!("{},VERTCS[\"EGM96\",VDATUM[\"EGM96_Geoid\"],PARAMETER[\"Vertical_Shift\",0.0],UNIT[\"Meter\",1.0]]", esri(zone));
        for prj in [esri(zone), ogc(zone, ""), ogc(zone, &own), raised, format!("\u{feff}{}\r\n", esri(zone).to_uppercase())] {
            let mut s = site(code, EAST, NORTH);
            let path = shapefile("prj", &[("shp", &one_point()), ("prj", prj.as_bytes())]);
            let r = run(&mut s, "import_cad", json!({"path": path}));
            assert_eq!((r["map"]["file_crs"]["code"].as_u64(), r["map"]["converted"].as_bool()), (Some(code.into()), Some(false)), "{prj}");
            assert!(points(&s, &r)[0].dist(P2(1000.0, 2000.0)) < 0.01);
        }
    }
}

#[test]
fn heights_a_prj_gives_in_feet_are_said() {
    let shape = shp(11, &[shp_point(11, EAST, NORTH, &[100.0])]);
    let feet = "\"NAVD88 height (ft)\",%[\"North_American_Vertical_Datum_1988\"],UNIT[\"Foot\",0.3048]]";
    let own = ogc(32, ",AUTHORITY[\"EPSG\",\"7791\"]");
    for (prj, said) in [
        (format!("{},VERTCS[{}", esri(32), feet.replace('%', "VDATUM")), true),
        (format!("COMPD_CS[\"RDN2008 + NAVD88\",{own},VERT_CS[{}]", feet.replace('%', "VERT_DATUM")), true),
        (esri(32), false),
    ] {
        let mut s = rdn();
        let r = run(&mut s, "import_cad", json!({"path": shapefile("feet", &[("shp", &shape), ("prj", prj.as_bytes())])}));
        assert_eq!(r["map"]["file_crs"]["code"], 7791, "{r}");
        assert_eq!(notes(&r).contains("read as metres, though its .prj gives them in another unit"), said, "{r}");
    }
}

#[test]
fn a_prj_that_isn_t_what_it_is_called_is_refused() {
    let mut s = rdn();
    let shape = one_point();
    let ask = |s: &mut Session, prj: &[u8]| {
        let path = shapefile("wrong", &[("shp", &shape), ("prj", prj)]);
        let e = fails(s, "import_cad", json!({"path": path}));
        assert!(e.contains("give `crs`, as `\"crs\": \"EPSG:7792\"`") && e.len() < 1000, "{e}");
        // The system given wins, whatever the .prj is.
        let r = run(s, "import_cad", json!({"path": path, "crs": 7791}));
        assert_eq!(r["map"]["file_crs"]["code"], 7791);
        // And the reply says why the .prj wasn't believed, as the refusal did.
        let why = e.split_once("plots.shp: ").unwrap().1.split_once(": give `crs`").unwrap().0;
        assert!(notes(&r).contains(&format!("{why}; read in EPSG:7791 (RDN2008 / UTM zone 32N), the `crs` given")), "{r}");
        run(s, "undo", json!({}));
        e
    };
    for (from, to) in [
        ("Central_Meridian\",9.0", "Central_Meridian\",10.0"),
        ("Central_Meridian\",9.0", "Central_Meridian\",1e999"),
        ("500000.0", "inf"),
        ("UNIT[\"Meter\",1.0]", "UNIT[\"Meter\",-infinity]"),
        ("0.9996", "0.9998"),
        ("500000.0", "1500000.0"),
        ("False_Northing\",0.0", "False_Northing\",10000000.0"),
        ("Latitude_Of_Origin\",0.0", "Latitude_Of_Origin\",NaN"),
        ("298.257222101", "297.0"),
        ("\"Greenwich\",0.0", "\"Rome\",12.45233333333333"),
        ("UNIT[\"Meter\",1.0]", "UNIT[\"Foot\",0.3048]"),
        ("Transverse_Mercator", "Lambert_Conformal_Conic"),
        ("PARAMETER[\"Central_Meridian\",9.0],", ""),
        ("GCS_RDN2008\",DATUM[\"D_Rete_Dinamica_Nazionale_2008", "GCS_ETRS_1989\",DATUM[\"D_ETRS_1989"),
        ("PROJECTION[\"Transverse_Mercator\"],", "PROJECTION[\"Transverse_Mercator\"],PARAMETER[\"Azimuth\",30.0],"),
    ] {
        let prj = esri(32);
        assert!(prj.contains(from), "{from}");
        let e = ask(&mut s, prj.replacen(from, to, 1).as_bytes());
        assert!(e.contains("RDN2008_UTM_Zone_32N") && e.contains("EPSG:7791 (RDN2008 / UTM zone 32N)"), "{to}: {e}");
    }
    // A code of its own that the rest of it contradicts, one of its parts' only, and one of another authority.
    let e = ask(&mut s, ogc(32, ",AUTHORITY[\"EPSG\",\"7792\"]").as_bytes());
    assert!(e.contains("EPSG:7792 (RDN2008 / UTM zone 33N)"), "{e}");
    let e = ask(&mut s, ogc(32, "").replace("RDN2008 / UTM", "Town").as_bytes());
    assert!(e.contains("Town zone 32N"), "{e}");
    ask(&mut s, ogc(32, ",AUTHORITY[\"ESRI\",\"7791\"]").replace("RDN2008 / UTM", "Town").as_bytes());
    for prj in [&b""[..], b"PROJCS", b"PROJCS[", b"\xff\xfe\x00", b"+proj=utm +zone=32", b"LOCAL_CS[\"Site\",UNIT[\"metre\",1]]", b"]]]["] {
        ask(&mut s, prj);
    }
    ask(&mut s, "PROJCS[".repeat(5000).as_bytes());
    ask(&mut s, &vec![b' '; 100_000]);
    // One that names another system than the one given is said.
    let path = shapefile("wrong", &[("shp", &shape), ("prj", esri(33).as_bytes())]);
    assert!(notes(&run(&mut s, "import_cad", json!({"path": path, "crs": 7791}))).contains("the file is in EPSG:7792"));
    assert!(fails(&mut s, "import_cad", json!({"path": path, "name": "b"})).contains("doesn't convert between them"));
}

#[test]
fn a_prj_s_other_spellings_of_known_grids() {
    let gcs = |name: &str, datum: &str, spheroid: &str| {
        format!("GEOGCS[\"{name}\",DATUM[\"{datum}\",SPHEROID[{spheroid}]],PRIMEM[\"Greenwich\",0.0],UNIT[\"Degree\",0.0174532925199433]]")
    };
    let grid = |name: &str, base: String, method: &str, params: &[(&str, f64)]| {
        let params: String = params.iter().map(|(k, v)| format!("PARAMETER[\"{k}\",{v:?}],")).collect();
        format!("PROJCS[\"{name}\",{base},PROJECTION[\"{method}\"],{params}UNIT[\"Meter\",1.0]]")
    };
    let utm =
        [("False_Easting", 5e5), ("False_Northing", 0.0), ("Central_Meridian", 9.0), ("Scale_Factor", 0.9996), ("Latitude_Of_Origin", 0.0)];
    let wgs = || gcs("GCS_WGS_1984", "D_WGS_1984", "\"WGS_1984\",6378137.0,298.257223563");
    let france = [
        ("False_Easting", 7e5),
        ("False_Northing", 6.6e6),
        ("Central_Meridian", 3.0),
        ("Standard_Parallel_1", 44.0),
        ("Standard_Parallel_2", 49.0),
        ("Latitude_Of_Origin", 46.5),
    ];
    let britain = [
        ("False_Easting", 4e5),
        ("False_Northing", -1e5),
        ("Central_Meridian", -2.0),
        ("Scale_Factor", 0.9996012717),
        ("Latitude_Of_Origin", 49.0),
    ];
    let swiss = [
        ("False_Easting", 2.6e6),
        ("False_Northing", 1.2e6),
        ("Scale_Factor", 1.0),
        ("Azimuth", 90.0),
        ("Longitude_Of_Center", 7.439583333333333),
        ("Latitude_Of_Center", 46.95240555555556),
    ];
    let italy = [
        ("False_Easting", 1.5e6),
        ("False_Northing", 0.0),
        ("Central_Meridian", 9.0),
        ("Scale_Factor", 0.9996),
        ("Latitude_Of_Origin", 0.0),
    ];
    for (prj, code) in [
        (grid("WGS_1984_UTM_Zone_32N", wgs(), "Transverse_Mercator", &utm), 32632),
        (
            grid(
                "ETRS_1989_UTM_Zone_32N",
                gcs("GCS_ETRS_1989", "D_ETRS_1989", "\"GRS_1980\",6378137.0,298.257222101"),
                "Transverse_Mercator",
                &utm,
            ),
            25832,
        ),
        (
            grid(
                "Monte_Mario_Italy_1",
                gcs("GCS_Monte_Mario", "D_Monte_Mario", "\"International_1924\",6378388.0,297.0"),
                "Transverse_Mercator",
                &italy,
            ),
            3003,
        ),
        (
            grid(
                "RGF_1993_Lambert_93",
                gcs("GCS_RGF_1993", "D_RGF_1993", "\"GRS_1980\",6378137.0,298.257222101"),
                "Lambert_Conformal_Conic",
                &france,
            ),
            2154,
        ),
        (
            grid(
                "British_National_Grid",
                gcs("GCS_OSGB_1936", "D_OSGB_1936", "\"Airy_1830\",6377563.396,299.3249646"),
                "Transverse_Mercator",
                &britain,
            ),
            27700,
        ),
        (
            grid(
                "CH1903+_LV95",
                gcs("GCS_CH1903+", "D_CH1903+", "\"Bessel_1841\",6377397.155,299.1528128"),
                "Hotine_Oblique_Mercator_Azimuth_Center",
                &swiss,
            ),
            2056,
        ),
    ] {
        assert_eq!(crate::gis::prj::read(&prj), Ok(code), "{prj}");
    }
    // Its own name but another's frame.
    let e = crate::gis::prj::read(&grid("British_National_Grid", wgs(), "Transverse_Mercator", &britain)).unwrap_err();
    assert!(e.contains("EPSG:27700"), "{e}");
    // Every plain grid of the dataset is found by its own definition, its codes taken off.
    let mut seen = 0;
    for code in (2000..33000u16).step_by(19) {
        let Some(d) = crs_definitions::from_code(code).filter(|d| d.wkt.starts_with("PROJCS")) else { continue };
        let bare = without_codes(d.wkt);
        let found = crate::gis::prj::read(&bare).unwrap_or_else(|e| panic!("{code}: {e}"));
        assert!(found == u32::from(code) || crate::crs::name(found) == crate::crs::name(code.into()), "{code} read as {found}");
        assert_eq!(crate::gis::prj::read(d.wkt), Ok(code.into()), "by its code");
        seen += 1;
    }
    assert!(seen > 150, "{seen}");
}

/// `wkt` without its AUTHORITY parts.
fn without_codes(wkt: &str) -> String {
    let mut parts = wkt.split(",AUTHORITY[");
    let mut out = parts.next().unwrap().to_string();
    for p in parts {
        out.push_str(p.split_once(']').unwrap().1);
    }
    out
}

#[test]
fn a_shapefile_without_a_prj_is_asked_for_its_system() {
    let mut s = rdn();
    // Numbers that could be degrees are no system either: a Shapefile has no standard one.
    for shape in [one_point(), shp(1, &[shp_point(1, 9.0, 45.0, &[])])] {
        let e = fails(&mut s, "import_cad", json!({"path": shapefile("noprj", &[("shp", &shape)])}));
        assert!(e.contains("plots.shp") && e.contains("no .prj beside it") && e.contains("give `crs`"), "{e}");
    }
    let path = shapefile("noprj", &[("shp", &shp(1, &[shp_point(1, 9.0, 45.0, &[])]))]);
    let r = run(&mut s, "import_cad", json!({"path": path, "crs": "EPSG:4326"}));
    assert_eq!(r["map"]["converted"], true, "{r}");
    assert!(!notes(&r).contains(".prj") && !notes(&r).contains("the `crs` given"), "it says nothing else: {r}");
}

#[test]
fn layers_are_named_by_a_field_of_each_type() {
    let mut s = rdn();
    let fields: &[(&[u8], u8, u8, u8)] = &[
        (b"text", b'C', 12, 0),
        (b"whole", b'N', 8, 0),
        (b"real", b'N', 9, 3),
        (b"float", b'F', 20, 11),
        (b"day", b'D', 8, 0),
        (b"yes", b'L', 1, 0),
        (b"memo", b'M', 10, 0),
    ];
    let rows: [(bool, &[&[u8]]); 4] = [
        (false, &[b"  a\\Pb", b"      12", b"    1.500", b" 2.50000000000e+003", b"20260131", b"y", b""]),
        (false, &[b"12", b"     -12", b"-3.000", b"2500", b"19991231", b"N", b""]),
        (false, &[b"", b"********", b"", b"", b"00000000", b"?", b""]),
        (false, &[b"\0\0\0\0\0\0\0\0\0\0\0\0", b"", b"", b"", b"", b" ", b""]),
    ];
    let shapes = shp(1, &[1.0, 2.0, 3.0, 4.0].map(|x| shp_point(1, EAST + x, NORTH, &[])));
    let path = shapefile("fields", &[("shp", &shapes), ("dbf", &dbf(3, fields, &rows)), ("prj", esri(32).as_bytes())]);
    for (by, want) in [
        ("text", ["12", "a/Pb", "_none"]),
        ("whole", ["-12", "12", "_none"]),
        ("real", ["-3.0", "1.5", "_none"]),
        ("day", ["1999-12-31", "2026-01-31", "_none"]),
        ("yes", ["false", "true", "_none"]),
    ] {
        let r = run(&mut s, "import_cad", json!({"path": path, "layer_by": by, "name": by, "point_size": 0}));
        assert_eq!(layer_names(&s, &r), want, "{by}");
        assert_eq!(on_layer(&s, &r, want[1]), "point");
        assert_eq!(r["map"]["fields"], json!(["day", "float", "memo", "real", "text", "whole", "yes"]));
    }
    let r = run(&mut s, "import_cad", json!({"path": path, "layer_by": "float"}));
    assert_eq!(layer_names(&s, &r), ["2500", "2500.0", "_none"]);
    // Names are matched as a GeoJSON's are, whole and with their case; an unknown one is told what there is.
    for by in ["Text", "tex", "TEXT"] {
        let e = fails(&mut s, "import_cad", json!({"path": path, "layer_by": by, "name": "x"}));
        assert!(e.contains(&format!("no feature has a property `{by}`; they have: day, float, memo, real, text, whole, yes")), "{e}");
    }
    // A text of more than 255 letters has the rest of its length where a number has its decimals.
    let mut table = dbf(3, &[(b"long", b'C', 44, 1), (b"k", b'C', 5, 0)], &[]);
    table.truncate(table.len() - 1);
    table[4] = 1;
    table[10..12].copy_from_slice(&306u16.to_le_bytes());
    table.extend([&b" "[..], &[b'x'; 300], b"after"].concat());
    let long = shapefile("fields-long", &[("shp", &one_point()), ("dbf", &table), ("prj", esri(32).as_bytes())]);
    let r = run(&mut s, "import_cad", json!({"path": long, "layer_by": "k", "name": "long"}));
    assert_eq!(layer_names(&s, &r), ["after"]);
    let e = fails(&mut s, "import_cad", json!({"path": path, "layer_by": "memo", "name": "x"}));
    assert!(e.contains("`memo`") && e.contains("text, a number, a date or a logical"), "{e}");
}

#[test]
fn a_table_s_accents_survive() {
    let mut s = rdn();
    let shapes = shp(1, &[shp_point(1, EAST, NORTH, &[]), shp_point(1, EAST + 5.0, NORTH, &[])]);
    let prj = esri(32);
    let mut n = 0;
    let mut read = |table: &[u8], cpg: Option<&[u8]>| {
        let mut files: Vec<(&str, &[u8])> = vec![("shp", &shapes), ("dbf", table), ("prj", prj.as_bytes())];
        files.extend(cpg.map(|c| ("cpg", c)));
        n += 1;
        let r = run(&mut s, "import_cad", json!({"path": shapefile("accents", &files), "layer_by": "k", "name": format!("n{n}")}));
        (layer_names(&s, &r), notes(&r))
    };
    let western: &[&[u8]] = &[b"Citt\xe0", b"Per\xf2 \x80"];
    let utf8: &[&[u8]] = &["Città".as_bytes(), "Però €".as_bytes()];
    let want = vec!["Città".to_string(), "Però €".to_string()];
    // What a .cpg says wins over the table's language byte, which wins over a guess.
    for (table, cpg) in [
        (names(0x58, western), None),
        (names(0x03, western), None),
        (names(0xc9, western), Some(&b"1252"[..])),
        (names(0, western), Some(b"ANSI 1252")),
        (names(0, western), Some(b"cp1252\r\n")),
        (names(0, western), Some(b"ISO-8859-1")),
        (names(0, western), Some(b"88591")),
        (names(0x57, utf8), Some(b"UTF-8")),
        (names(0x57, utf8), Some(b"\xef\xbb\xbfutf8\n")),
        (names(0, utf8), Some(b"65001")),
    ] {
        assert_eq!(read(&table, cpg), (want.clone(), String::new()), "{cpg:?}");
    }
    assert_eq!(read(&names(0xc9, &[b"\xcf\xe0\xf0\xea", b"x"]), None).0, ["x", "Парк"], "a Cyrillic table");
    // Nothing says: UTF-8 when it all is, else Windows-1252, and either is said to be a guess.
    // What settles it is a .cpg, or, when what is said is a page this can't read, text saved in one it can.
    let (settles, again) = ("a .cpg file beside it with the encoding's name settles it", "save the Shapefile again with its text in UTF-8");
    for (table, cpg, page, why, fix) in [
        (names(0, western), None, "windows-1252", "doesn't say how its text is written", settles),
        (names(0, utf8), None, "UTF-8", "doesn't say how its text is written", settles),
        (names(0x57, western), None, "windows-1252", "the code page of the computer that wrote it", settles),
        (names(0x57, utf8), None, "UTF-8", "the code page of the computer that wrote it", settles),
        (names(0x6b, western), None, "windows-1252", "language byte 0x6b isn't one this version knows", settles),
        (names(0, western), Some(&b"klingon"[..]), "windows-1252", "`klingon`", again),
        (names(0, western), Some(b"850"), "windows-1252", "`850`", again),
        (names(0, western), Some(b"UTF-16"), "windows-1252", "`UTF-16`", again),
        (names(0x02, western), None, "windows-1252", "code page 850", again),
    ] {
        let (layers, said) = read(&table, cpg);
        assert_eq!(layers, want);
        assert!(said.contains("a guess") && said.contains(page) && said.contains(why), "{cpg:?}: {said}");
        assert!(said.contains(fix) && !(fix == again && said.contains(settles)), "{cpg:?}: {said}");
    }
    // Plain letters are the same in all of them: nothing to say.
    assert_eq!(read(&names(0, &[b"a", b"b"]), None), (vec!["a".into(), "b".into()], String::new()));
    // Accents only at the end of words, where the first byte of a UTF-8 letter would be.
    for byte in [0, 0x57] {
        let (layers, said) = read(&names(byte, &[b"Citt\xe0", b"x"]), None);
        assert!(layers == ["Città", "x"] && said.contains("windows-1252, a guess"), "{layers:?}: {said}");
    }
    // A letter cut in two at the field's end is dropped, not a guess of another page.
    let long = "à".repeat(11);
    let (layers, _) = read(&names(0, &[&long.as_bytes()[..20], &[b"b", &long.as_bytes()[..19]].concat()]), None);
    assert_eq!(layers, [format!("b{}", "à".repeat(9)), "à".repeat(10)]);
    // Text that isn't what its .cpg says.
    let (_, said) = read(&names(0, western), Some(b"UTF-8"));
    assert!(said.contains("isn't UTF-8"), "{said}");
    // A field's name has accents too.
    let table = dbf(0x57, &[(b"citt\xe0", b'C', 5, 0)], &[(false, &[b"x"]), (false, &[b"y"])]);
    let files: &[(&str, &[u8])] = &[("shp", &shapes), ("dbf", &table), ("prj", prj.as_bytes())];
    let r = run(&mut s, "import_cad", json!({"path": shapefile("accents", files), "layer_by": "città", "name": "field"}));
    assert_eq!(layer_names(&s, &r), ["x", "y"]);
}

#[test]
fn a_null_shape_or_a_deleted_row_moves_no_name() {
    let mut s = rdn();
    let at = |x: f64| shp_point(1, EAST + x, NORTH, &[]);
    let patch = shp_parts(31, Some(&[0]), &[[EAST, NORTH]; 3], &[]);
    let shapes = shp(1, &[at(1.0), SHP_NULL.to_vec(), at(3.0), patch, at(5.0)]);
    let rows: [(bool, &[&[u8]]); 5] =
        [(false, &[b"one"]), (false, &[b"two"]), (true, &[b"three"]), (false, &[b"four"]), (false, &[b"five"])];
    let table = dbf(3, &[(b"k", b'C', 9, 0)], &rows);
    let path = shapefile("order", &[("shp", &shapes), ("dbf", &table), ("prj", esri(32).as_bytes())]);
    let r = run(&mut s, "import_cad", json!({"path": path, "layer_by": "k", "point_size": 0}));
    let mut at: Vec<(String, f64)> = import(&s, &r)
        .2
        .dxf()
        .entities
        .iter()
        .map(|e| (e.layer.clone(), if let Shape::Point(p) = e.shape { (p.0 - EAST).round() } else { 0.0 }))
        .collect();
    at.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(at, [("five".to_string(), 5.0), ("one".to_string(), 1.0)]);
    let left = &r["map"]["left_out"];
    assert_eq!(left["a feature with no geometry"], 1, "{r}");
    assert_eq!(
        (left["a feature whose row is deleted"].as_u64(), left["a MultiPatch, a surface in 3D"].as_u64()),
        (Some(1), Some(1)),
        "{r}"
    );
    // Deleted without `layer_by` too; a file of nothing else says why it draws nothing.
    let r = run(&mut s, "import_cad", json!({"path": path, "name": "all", "point_size": 0}));
    assert_eq!((r["entities"].as_u64(), r["map"]["features"].as_u64()), (Some(2), Some(4)));
    let path = shapefile("order", &[("shp", &shp(31, &[shp_parts(31, Some(&[0]), &[[1.0, 2.0]], &[])])), ("prj", esri(32).as_bytes())]);
    let e = fails(&mut s, "import_cad", json!({"path": path, "name": "patch"}));
    assert!(e.contains("nothing to draw") && e.contains("MultiPatch"), "{e}");
}

#[test]
fn records_out_of_order_are_refused() {
    let mut s = rdn();
    let numbered = |numbers: [u32; 3]| {
        let mut f = shp(1, &[1.0, 2.0, 3.0].map(|x| shp_point(1, EAST + x, NORTH, &[])));
        for (i, n) in numbers.iter().enumerate() {
            f[100 + 28 * i..][..4].copy_from_slice(&n.to_be_bytes());
        }
        shapefile("numbers", &[("shp", &f), ("prj", esri(32).as_bytes())])
    };
    // Counted from 1, from 0, or not at all.
    for numbers in [[1, 2, 3], [0, 1, 2], [0, 0, 0]] {
        run(&mut s, "import_cad", json!({"path": numbered(numbers), "name": format!("{numbers:?}")}));
    }
    // A shape written again at the end, as an editor that didn't pack the file leaves it.
    for numbers in [[1, 2, 1], [1, 3, 2], [1, 2, u32::MAX]] {
        let e = fails(&mut s, "import_cad", json!({"path": numbered(numbers), "name": "x"}));
        assert!(e.contains("out of order") && e.contains("save it again"), "{e}");
    }
}

/// The .shx that says where records are: byte and length of the content, each.
fn shx(entries: &[(usize, usize)]) -> Vec<u8> {
    let mut f = shp(1, &[]);
    f[24..28].copy_from_slice(&(50 + 4 * entries.len() as u32).to_be_bytes());
    for n in entries.iter().flat_map(|(at, long)| [at / 2, long / 2]) {
        f.extend((n as u32).to_be_bytes());
    }
    f
}

#[test]
fn a_shapefile_edited_in_place_is_read_by_its_index() {
    let mut s = rdn();
    let numbered = |numbers: &[u32], gap: usize| {
        // `gap` bytes left after the first record, by a shape that was longer before.
        let mut f = shp(1, &[]);
        for (i, n) in numbers.iter().enumerate() {
            f.extend(n.to_be_bytes().into_iter().chain(10u32.to_be_bytes()));
            f.extend(shp_point(1, EAST + 100.0 * i as f64, NORTH, &[]));
            f.extend(vec![0x9f; if i == 0 { gap } else { 0 }]);
        }
        let words = (f.len() / 2) as u32;
        f[24..28].copy_from_slice(&words.to_be_bytes());
        f
    };
    let table = names(3, &[b"a", b"b"]);
    let prj = esri(32);
    let said = |s: &mut Session, name: &str, f: &[u8], index: &[u8]| {
        let path = shapefile(name, &[("shp", f), ("shx", index), ("dbf", &table), ("prj", prj.as_bytes())]);
        let r = run(s, "import_cad", json!({"path": path, "name": name, "layer_by": "k", "point_size": 0}));
        let mut xs: Vec<i64> = points(s, &r).iter().map(|p| (p.0 / 1000.0).round() as i64).collect();
        xs.dedup();
        (xs, layer_names(s, &r), notes(&r))
    };
    let xs = |s: &mut Session, name: &str, f: &[u8], index: &[u8]| {
        let (xs, layers, notes) = said(s, name, f, index);
        assert_eq!(notes, "");
        (xs, layers)
    };
    let (both, layers) = xs(&mut s, "plain", &numbered(&[1, 2], 0), &shx(&[(100, 20), (128, 20)]));
    assert_eq!((both.len(), layers.len()), (2, 2));
    // Bytes no record owns between two of them.
    let (gap, _, notes) = said(&mut s, "gap", &numbered(&[1, 2], 16), &shx(&[(100, 20), (144, 20)]));
    assert!(gap == both && notes.contains("16 bytes") && notes.contains(".shx"), "{notes}");
    // The first shape written again at the end: the index has the new one first, and the old one nowhere.
    let (again, layers, notes) = said(&mut s, "again", &numbered(&[1, 2, 1], 0), &shx(&[(156, 20), (128, 20)]));
    assert_eq!((again.len(), layers.len()), (2, 2));
    assert!(notes.contains("28 bytes"), "{notes}");
    assert!(again.contains(&(both[0] + 200)) && again.contains(&both[1]) && !again.contains(&both[0]), "{again:?} of {both:?}");

    // An index that isn't this file's is passed over, and the records are read as they lie.
    for (i, bad) in
        [shx(&[(100, 20), (130, 20)]), shx(&[(100, 20), (9000, 20)]), shx(&[(100, 24), (128, 20)]), shx(&[(4, 20)]), vec![1; 90]]
            .iter()
            .enumerate()
    {
        assert_eq!(xs(&mut s, &format!("bad{i}"), &numbered(&[1, 2], 0), bad).0, both);
    }
    // Cut or changed at any byte it is one or the other, and nothing worse.
    let (budget, file, index) = (crate::memory::Budget::none(), numbered(&[1, 2], 0), shx(&[(100, 20), (128, 20)]));
    let read = |index: &[u8]| {
        let beside = crate::gis::shapefile::Beside { shx: Some(Ok(index)), ..Default::default() };
        crate::gis::shapefile::read(&file, &beside, None, &budget)
    };
    for n in 0..index.len() {
        assert_eq!(read(&index[..n]).unwrap().features.len(), 2);
        for to in [0, 1, 0x7f, 0xff] {
            let mut bad = index.clone();
            bad[n] = to;
            assert!(read(&bad).is_ok_and(|d| d.features.len() <= 2));
        }
    }
    let path = shapefile("lost", &[("shp", &numbered(&[1, 2], 16)), ("prj", prj.as_bytes())]);
    let e = fails(&mut s, "import_cad", json!({"path": path, "name": "x"}));
    assert!(e.contains("feature 2") && e.contains(".shx"), "{e}");
}

#[test]
fn an_index_older_than_its_file_loses_no_shape() {
    let mut s = rdn();
    let f = shp(1, &[0.0, 100.0, 200.0].map(|x| shp_point(1, EAST + x, NORTH, &[])));
    let (table, prj) = (names(3, &[b"a", b"b", b"c"]), esri(32));
    let indexes = [
        ("two", shx(&[(100, 20), (128, 20)])),
        ("none", shx(&[])),
        ("thrice", shx(&[(100, 20), (100, 20), (100, 20)])),
        ("null", shx(&[(100, 20), (0, 0)])),
        // The second within the first.
        ("within", shx(&[(100, 20), (108, 20)])),
    ];
    for (name, index) in &indexes {
        let mut files: Vec<(&str, &[u8])> = vec![("shp", &f), ("shx", index), ("prj", prj.as_bytes())];
        let r = run(&mut s, "import_cad", json!({"path": shapefile("stale", &files), "name": name, "point_size": 0}));
        assert_eq!((points(&s, &r).len(), notes(&r).contains(".shx")), (3, false), "{name}: {}", notes(&r));
        files.push(("dbf", &table));
        let p = json!({"path": shapefile("stale_named", &files), "name": format!("{name} named"), "layer_by": "k", "point_size": 0});
        let r = run(&mut s, "import_cad", p);
        assert_eq!((points(&s, &r).len(), layer_names(&s, &r).len(), notes(&r).as_str()), (3, 3, ""), "{name}");
    }
}

#[test]
fn the_files_beside_a_shapefile_are_found_whatever_their_case() {
    let table = names(3, &[b"lake"]);
    let prj = esri(32);
    for exts in [["shp", "DBF", "PRJ"], ["SHP", "dbf", "prj"], ["Shp", "Dbf", "pRj"], ["SHP", "DBF", "PRJ"]] {
        let mut s = rdn();
        let path = shapefile("case", &[(exts[0], &one_point()), (exts[1], &table), (exts[2], prj.as_bytes())]);
        let r = run(&mut s, "import_cad", json!({"path": path, "layer_by": "k"}));
        assert_eq!((layer_names(&s, &r), notes(&r).as_str()), (vec!["lake".to_string()], ""), "{exts:?}");
    }
    let mut s = rdn();
    // Without its table: said, and an error when a field of it is asked for. So is a folder of its name.
    let path = shapefile("case", &[("shp", &one_point()), ("prj", prj.as_bytes())]);
    for folder in [false, true] {
        if folder {
            std::fs::create_dir(std::path::Path::new(&path).with_extension("dbf")).unwrap();
        }
        let r = run(&mut s, "import_cad", json!({"path": path, "name": format!("t{folder}")}));
        assert!(notes(&r).contains("no .dbf beside it") && r["map"]["fields"] == json!([]), "{r}");
        let e = fails(&mut s, "import_cad", json!({"path": path, "layer_by": "k", "name": "x"}));
        assert!(e.contains("plots.shp") && e.contains("no .dbf beside it") && e.contains("`layer_by`"), "{e}");
    }
}

#[test]
fn a_shapefile_is_refused_on_a_central_folder() {
    use crate::central::{Replica, folder::Folder};
    let root = tempfile::tempdir().unwrap();
    let folder = Folder::create_at(root.path(), (*rdn().model).clone()).unwrap();
    let mut replica = Replica::join_folder(&folder, "author").unwrap();
    let path = shapefile("central", &[("shp", &one_point()), ("prj", esri(32).as_bytes())]);
    for p in [json!({"path": path}), json!({"path": path, "crs": 7791})] {
        let e = replica.run("import_cad", &p).unwrap_err();
        assert!(e.contains("central folder") && e.contains(".dbf") && e.contains("GeoJSON"), "{e}");
    }
    // A GeoJSON is one file: it comes in.
    replica.run("import_cad", &json!({"path": write("central", "p.geojson", parcels(Some("EPSG:7791")))})).unwrap();
}

#[test]
fn hostile_shapefiles_never_panic() {
    use crate::gis::shapefile::{Beside, read};
    let budget = crate::memory::Budget::none();
    let square: Vec<[f64; 2]> = vec![[0.0, 0.0], [0.0, 9.0], [9.0, 9.0], [0.0, 0.0]];
    let polygon = |kind| shp_parts(kind, Some(&[0]), &square, &[&[1.0; 4], &[1.0; 4]]);
    let table = names(3, &[b"a", b"b"]);
    let prj = esri(32);
    let whole = shp(15, &[polygon(15), polygon(15)]);
    let beside = Beside { dbf: Some(Ok(&table)), prj: Some(Ok(prj.as_bytes())), cpg: Some(Ok(b"UTF-8")), shx: None };
    let good = read(&whole, &beside, Some("k"), &budget).unwrap();
    assert_eq!(good.features.len(), 2);
    // Cut at every byte, each of its files; then every byte of each changed.
    for n in 0..whole.len() {
        assert!(read(&whole[..n], &beside, Some("k"), &budget).is_err(), "{n} of its {} bytes", whole.len());
    }
    for n in 0..table.len() - 1 {
        let cut = Beside { dbf: Some(Ok(&table[..n])), ..beside };
        assert!(read(&whole, &cut, Some("k"), &budget).is_err(), "{n} bytes of the table");
        let said = read(&whole, &cut, None, &budget).unwrap();
        assert!(!said.notes.is_empty() && said.features.len() == 2, "{n}");
    }
    for n in 0..prj.len() {
        let cut = Beside { prj: Some(Ok(&prj.as_bytes()[..n])), ..beside };
        assert_eq!(read(&whole, &cut, None, &budget).unwrap().crs, crate::gis::FileCrs::Unknown, "{n}");
    }
    for to in [0, 1, 0x7f, 0x80, 0xff] {
        for n in 0..whole.len() {
            let mut bad = whole.clone();
            bad[n] = to;
            let _ = read(&bad, &beside, Some("k"), &budget);
        }
        for n in 0..table.len() {
            let mut bad = table.clone();
            bad[n] = to;
            let _ = read(&whole, &Beside { dbf: Some(Ok(&bad)), ..beside }, Some("k"), &budget);
        }
    }
    for n in 0..prj.len() {
        let mut bad = prj.clone().into_bytes();
        bad[n] = [0, b'[', b'"', b'9', 0xff][n % 5];
        let _ = read(&whole, &Beside { prj: Some(Ok(&bad)), ..beside }, None, &budget);
    }
    // Counts that are lies, each refused before any memory is taken for it.
    let put = |mut c: Vec<u8>, at: usize, n: u32| {
        c[at..at + 4].copy_from_slice(&n.to_le_bytes());
        c
    };
    let long = |n: usize| shp_parts(3, Some(&[0]), &(0..n).map(|i| [i as f64, 0.0]).collect::<Vec<_>>(), &[]);
    for (what, content, says) in [
        ("four billion points", put(polygon(15), 40, u32::MAX), "more points than"),
        ("four billion parts", put(polygon(15), 36, u32::MAX), "more points than"),
        ("four billion of a multipoint", put(shp_parts(8, None, &square, &[]), 36, u32::MAX), "more points than"),
        ("one point too many", put(shp_parts(5, Some(&[0]), &square, &[]), 40, 5), "more points than"),
        ("a part past the end", put(polygon(15), 44, 5), "a part"),
        ("a part from the middle", put(polygon(15), 44, 1), "a part"),
        ("parts backwards", shp_parts(3, Some(&[0, 3, 1]), &square, &[]), "a part"),
        ("points of no part", shp_parts(3, Some(&[]), &square, &[]), "a part"),
        ("heights cut", shp_parts(13, Some(&[0]), &square, &[&[1.0; 2]]), "more points than"),
        ("a point cut", shp_point(1, 1.0, 2.0, &[])[..12].to_vec(), "cut short"),
        ("a point's height cut", shp_point(11, 1.0, 2.0, &[]), "cut short"),
        ("a type there isn't", shp_point(99, 1.0, 2.0, &[]), "99"),
        ("not a number", shp_point(1, f64::NAN, 2.0, &[]), "isn't a number"),
        ("endless", shp_point(1, f64::INFINITY, 2.0, &[]), "past what a drawing holds"),
        ("huge", shp_point(1, 1.0, -1e300, &[]), "past what a drawing holds"),
        ("too high", shp_point(11, 1.0, 1.0, &[1e13]), "past what a drawing holds"),
        ("too many points", long(MAX_POINTS + 1), "points; clip it to the site"),
    ] {
        let e = read(&shp(5, &[content]), &beside, None, &budget).unwrap_err();
        assert!(e.contains(says) && e.contains("feature 1"), "{what}: {e}");
    }
    let e = read(&shp(5, &vec![SHP_NULL.to_vec(); MAX_FEATURES + 1]), &beside, None, &budget).unwrap_err();
    assert!(e.contains("more than 50000 features"), "{e}");
    let mut past = shp(5, &[SHP_NULL.to_vec()]);
    past[104..108].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(read(&past, &beside, None, &budget).unwrap_err().contains("past the end"));
    for bad in [&b""[..], b"PK\x03\x04", &[0; 200]] {
        assert!(read(bad, &beside, None, &budget).unwrap_err().contains("isn't a Shapefile"));
    }
    // A false count of rows: a table that doesn't go with the shapes names no layer.
    for count in [0, 1, 3, u32::MAX] {
        let bad = put(table.clone(), 4, count);
        let beside = Beside { dbf: Some(Ok(&bad)), ..beside };
        assert!(read(&whole, &beside, Some("k"), &budget).unwrap_err().contains("rows"), "{count}");
        assert!(read(&whole, &beside, None, &budget).unwrap().notes.concat().contains("rows"), "{count}");
    }
    // Heights that are "no data", or no number, are none, and a line with some of them is drawn without.
    for none in [-1e39, f64::NAN] {
        let z = shp(13, &[shp_parts(13, Some(&[0]), &square, &[&[1.0, none, 1.0, 1.0]])]);
        let data = read(&z, &Beside::default(), None, &budget).unwrap();
        assert!(!data.heights() && data.left_out.keys().any(|k| k.contains("heights")), "{none}");
        let z = shp(11, &[shp_point(11, 1.0, 2.0, &[none]), shp_point(11, 1.0, 2.0, &[3.0])]);
        let data = read(&z, &Beside::default(), None, &budget).unwrap();
        assert_eq!(data.points().map(|p| p.z).collect::<Vec<_>>(), [None, Some(3.0)], "{none}");
    }
    // Through the command: too large with its table, though neither is alone.
    let mut s = rdn();
    let mut fat = table.clone();
    fat.resize(20 << 20, b' ');
    let mut shape = one_point();
    shape.resize(20 << 20, 0);
    let path = shapefile("hostile", &[("shp", &shape), ("dbf", &fat), ("prj", prj.as_bytes())]);
    let e = fails(&mut s, "import_cad", json!({"path": path}));
    assert!(e.contains("with its .dbf") && e.contains("clip it to the site"), "{e}");
}

#[test]
fn a_shape_cut_at_any_word_is_refused_though_its_lengths_agree() {
    use crate::gis::shapefile::{Beside, read};
    let budget = crate::memory::Budget::none();
    let pts: Vec<[f64; 2]> = vec![[0.0, 0.0], [0.0, 9.0], [9.0, 9.0], [0.0, 0.0], [1.0, 2.0], [1.0, 3.0], [2.0, 2.0], [1.0, 2.0]];
    let (parts, eight) = (Some(&[0, 4][..]), [1.0; 8]);
    // Each with how many bytes of it must be there: the measures at the end may be missing.
    for (kind, content, needed) in [
        (1, shp_point(1, 1.0, 2.0, &[]), 20),
        (11, shp_point(11, 1.0, 2.0, &[3.0, 4.0]), 28),
        (8, shp_parts(8, None, &pts, &[]), 40 + 8 * 16),
        (18, shp_parts(18, None, &pts, &[&eight, &eight]), 40 + 8 * 16 + 16 + 8 * 8),
        (3, shp_parts(3, parts, &pts, &[]), 52 + 8 * 16),
        (5, shp_parts(5, parts, &pts, &[]), 52 + 8 * 16),
        (25, shp_parts(25, parts, &pts, &[&eight]), 52 + 8 * 16),
        (15, shp_parts(15, parts, &pts, &[&eight, &eight]), 52 + 8 * 16 + 16 + 8 * 8),
    ] {
        for n in (0..=content.len()).step_by(2) {
            let file = shp(kind, &[content[..n].to_vec()]);
            match read(&file, &Beside::default(), None, &budget) {
                Ok(d) => assert!(n >= needed && d.points().count() > 0, "{kind}: {n} bytes are enough"),
                Err(e) => assert!(n < needed && e.contains("feature 1: ") && !e.contains("end of the file"), "{kind}, {n}: {e}"),
            }
        }
    }
}

#[test]
fn a_shp_longer_than_its_header_says_is_noted() {
    let mut s = rdn();
    let mut shape = shp(1, &[1.0, 2.0, 3.0].map(|x| shp_point(1, EAST + x, NORTH, &[])));
    shape[24..28].copy_from_slice(&((100u32 + 28) / 2).to_be_bytes());
    let path = shapefile("longer", &[("shp", &shape), ("prj", esri(32).as_bytes())]);
    let r = run(&mut s, "import_cad", json!({"path": path}));
    assert_eq!(r["map"]["features"], 1);
    assert!(notes(&r).contains("128 bytes long and has 184: what is past them wasn't read"), "{r}");
}

#[test]
fn a_prj_s_code_is_believed_though_its_numbers_are_rounded_otherwise() {
    use crate::gis::prj::read;
    // As PROJ writes them: an azimuth of fewer digits, and GRS 80 where the dataset has WGS 84's ellipsoid.
    let krovak = "PROJCS[\"S-JTSK / Krovak East North\",GEOGCS[\"S-JTSK\",DATUM[\"System_of_the_Unified_Trigonometrical_Cadastral_Network\",\
                  SPHEROID[\"Bessel 1841\",6377397.155,299.1528128]],PRIMEM[\"Greenwich\",0],UNIT[\"degree\",0.0174532925199433]],\
                  PROJECTION[\"Krovak\"],PARAMETER[\"latitude_of_center\",49.5],PARAMETER[\"longitude_of_center\",24.8333333333333],\
                  PARAMETER[\"azimuth\",30.2881397527778],PARAMETER[\"pseudo_standard_parallel_1\",78.5],PARAMETER[\"scale_factor\",0.9999],\
                  PARAMETER[\"false_easting\",0],PARAMETER[\"false_northing\",0],UNIT[\"metre\",1],AUTHORITY[\"EPSG\",\"5514\"]]";
    let igm95 = ogc(32, ",AUTHORITY[\"EPSG\",\"3064\"]").replace("RDN2008", "IGM95").replace("Rete_Dinamica_Nazionale_2008", "IGM95");
    assert_eq!(read(krovak), Ok(5514));
    assert_eq!(read(&igm95), Ok(3064));
    // Past what rounding explains, another's: ten thousandths of a degree, a millimetre in a false easting, an ellipsoid of a century ago.
    for (text, from, to) in [
        (krovak, "30.2881397527778", "30.28824"),
        (&igm95, "500000", "500000.001"),
        (&igm95, "298.257222101", "298.26"),
        (&igm95, "\"central_meridian\",9", "\"central_meridian\",1e999"),
        (&igm95, "\"central_meridian\",9", "\"central_meridian\",inf"),
    ] {
        assert!(text.contains(from), "{from}");
        let e = read(&text.replace(from, to)).unwrap_err();
        assert!(e.contains("its .prj says it is EPSG:"), "{to}: {e}");
    }
}

#[test]
fn a_prj_s_code_isn_t_believed_without_a_frame() {
    let e = crate::gis::prj::read(
        "PROJCS[\"x\",PROJECTION[\"Transverse_Mercator\"],PARAMETER[\"central_meridian\",15],AUTHORITY[\"EPSG\",\"7791\"]]",
    );
    assert!(e.as_ref().is_err_and(|e| e.contains("EPSG:7791")), "{e:?}");
}

#[test]
fn a_prj_of_a_code_this_doesn_t_know_goes_by_its_name_or_is_asked_for() {
    let mut s = rdn();
    let known = ogc(32, ",AUTHORITY[\"EPSG\",\"102100\"]");
    let r = run(&mut s, "import_cad", json!({"path": shapefile("code", &[("shp", &one_point()), ("prj", known.as_bytes())])}));
    assert_eq!(r["map"]["file_crs"]["code"], 7791, "{r}");
    let town = known.replace("RDN2008 / UTM", "Town");
    let path = shapefile("code", &[("shp", &one_point()), ("prj", town.as_bytes())]);
    let e = fails(&mut s, "import_cad", json!({"path": path, "name": "x"}));
    assert!(e.contains("`Town zone 32N`, EPSG:102100") && e.contains("give `crs`"), "{e}");
    let r = run(&mut s, "import_cad", json!({"path": path, "name": "x", "crs": 7791}));
    assert!(notes(&r).contains("EPSG:102100") && notes(&r).contains("the `crs` given"), "{r}");
}

#[test]
fn a_file_beside_a_shapefile_that_can_t_be_read_stops_only_what_needs_it() {
    use crate::gis::{
        FileCrs,
        shapefile::{Beside, read},
    };
    let budget = crate::memory::Budget::none();
    let (shape, table, prj) = (one_point(), names(0, &[b"Citt\xe0"]), esri(32));
    let all = Beside { dbf: Some(Ok(&table)), cpg: Some(Ok(b"1252")), prj: Some(Ok(prj.as_bytes())), shx: None };
    let no = Some(Err("it is locked"));
    let d = read(&shape, &Beside { dbf: no, ..all }, None, &budget).unwrap();
    assert!(d.notes.concat().contains("its .dbf can't be read (it is locked)"), "{:?}", d.notes);
    let e = read(&shape, &Beside { dbf: no, ..all }, Some("k"), &budget).unwrap_err();
    assert!(e.contains("its .dbf can't be read (it is locked)") && e.contains("`layer_by`"), "{e}");
    let d = read(&shape, &Beside { prj: no, ..all }, None, &budget).unwrap();
    assert_eq!((d.crs, d.unnamed.as_deref()), (FileCrs::Unknown, Some("its .prj can't be read (it is locked)")));
    // The text is then a guess, and there is none to read without a table.
    let d = read(&shape, &Beside { cpg: no, ..all }, Some("k"), &budget).unwrap();
    assert!(d.notes.concat().contains("its .cpg can't be read (it is locked)") && d.notes.concat().contains("a guess"), "{:?}", d.notes);
    let d = read(&shape, &Beside { cpg: no, dbf: None, ..all }, None, &budget).unwrap();
    assert!(!d.notes.concat().contains(".cpg"), "{:?}", d.notes);
}

#[cfg(unix)]
#[test]
fn a_shapefile_comes_in_beside_files_no_one_may_read() {
    use std::os::unix::fs::PermissionsExt;
    let mut s = rdn();
    let (shape, table, prj) = (one_point(), names(3, &[b"lake"]), esri(32));
    let path = shapefile("locked", &[("shp", &shape), ("dbf", &table), ("cpg", b"1252"), ("prj", prj.as_bytes())]);
    for (i, ext) in ["dbf", "cpg", "prj"].into_iter().enumerate() {
        let side = std::path::Path::new(&path).with_extension(ext);
        std::fs::set_permissions(&side, std::fs::Permissions::from_mode(0o000)).unwrap();
        // The superuser may read any file: there is nothing to see then.
        if std::fs::File::open(&side).is_ok() {
            return;
        }
        let r = run(&mut s, "import_cad", json!({"path": path, "crs": 7791, "name": format!("m{i}")}));
        assert!(notes(&r).contains(&format!("its .{ext} can't be read (")), "{ext}: {r}");
        std::fs::set_permissions(&side, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
}

#[test]
fn a_guest_s_shapefile_is_refused_for_what_the_guest_can_t_send() {
    let mut s = rdn();
    let shape = crate::commands::base64(&one_point());
    let map = crate::commands::base64(parcels(Some("EPSG:7791")).as_bytes());
    let mut bring = |name: &str, bytes: &str, p: Value| {
        crate::cowork::import_for_guest(&mut s, "Bo", "import_cad", &p, name, bytes, crate::engine::MadeIn::default(), true)
    };
    for p in [json!({"path": "/home/bo/plots.SHP"}), json!({"path": "/home/bo/plots.SHP", "crs": 7791, "layer_by": "k"})] {
        let e = bring("plots.SHP", &shape, p).unwrap_err();
        assert!(e.contains("plots.SHP") && e.contains("one file") && e.contains(".dbf and .prj") && e.contains("GeoJSON"), "{e}");
        assert!(!e.contains("beside it"), "{e}");
    }
    bring("plots.geojson", &map, json!({"path": "/home/bo/plots.geojson", "layer_by": "use"})).unwrap();
}

// ---------- the check of a project's setup and layers against rules ----------

/// The invented rules the project of [`set_up`] meets.
fn rules() -> Value {
    json!({
        "crs": {"severity": "error", "allowed": ["EPSG:7791", 27700]},
        "true_north": {"severity": "error", "angle": 12.5, "tolerance": 0.25},
        "base_at_internal_origin": {"severity": "warning"},
        "base_height": {"severity": "warning", "min": 40_000, "max": 60_000},
        "survey_at_shared_zero": {"severity": "info", "tolerance": 5},
        "layers_same_crs": {"severity": "warning"},
        "layers_need_source": {"severity": "error"},
    })
}

/// A project 100 km north of its grid's equator, so its Survey Point can stand at the shared zero.
const LOW: f64 = 100_000.0;

fn set_up() -> Session {
    let mut s =
        placed(json!({"crs": "EPSG:7791", "eastings": EAST * 1000.0, "northings": LOW * 1000.0, "height": 50_000, "rotation": 12.5}));
    survey_at_zero(&mut s);
    s
}

fn survey_at_zero(s: &mut Session) {
    let zero = s.model.site().to_internal([0.0; 3]);
    run(s, "coordinates", json!({"survey": zero}));
}

/// A square plot by the origin of [`set_up`], as a map in `crs` (none: degrees), brought in as `name`.
fn plot(s: &mut Session, name: &str, crs: Option<&str>, more: Value) -> Value {
    let ring = if crs.is_some() { square(EAST, LOW, 20.0) } else { square(9.0, 0.9, 0.0002) };
    let text = collection(crs, vec![feature(json!({}), "Polygon", ring)]);
    // Tests run at once, each with a file of its own.
    let test = std::thread::current().name().unwrap_or("check").replace(':', "-");
    let mut p = json!({"path": write(&test, &format!("{name}.geojson"), text)});
    p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    run(s, "import_cad", p)
}

const OWN: Option<&str> = Some("EPSG:7791");

fn check(s: &mut Session, rules: Value) -> Value {
    run(s, "coordinates", json!({"check": rules}))
}

/// The rules `r` found broken, in order.
fn broken(r: &Value) -> Vec<&str> {
    r["findings"].as_array().unwrap().iter().map(|f| f["rule"].as_str().unwrap()).collect()
}

#[test]
fn a_project_that_meets_its_rules_has_no_findings() {
    let mut s = set_up();
    plot(&mut s, "plots", OWN, json!({"source": "Invented Survey", "licence": "CC0", "date": "2026-01"}));
    let r = check(&mut s, rules());
    assert_eq!(r["findings"], json!([]), "{r}");
    assert_eq!(r["checked"].as_array().unwrap().len(), 7, "{r}");
    let row = &r["layers"][0];
    assert_eq!(
        (row["kind"].as_str(), row["file"].as_str(), row["cad"].as_str()),
        (Some("map"), Some("plots.geojson"), Some("plots")),
        "{r}"
    );
    assert_eq!(
        (&row["file_crs"]["code"], &row["drawn_crs"]["code"], &row["converted"]),
        (&json!(7791), &json!(7791), &json!(false)),
        "{r}"
    );
    assert_eq!((&row["source"], &row["licence"], &row["date"]), (&json!("Invented Survey"), &json!("CC0"), &json!("2026-01")), "{r}");
    assert_eq!(row["off_mm"], 0.0, "{r}");
}

#[test]
fn each_rule_broken_alone_gives_its_own_finding() {
    type Break = fn(&mut Session);
    let breaks: [(&str, &str, &str, Break); 7] = [
        ("crs", "error", "EPSG:32632", |s| {
            run(s, "georeference", json!({"crs": "EPSG:32632"}));
        }),
        ("true_north", "error", "13° clockwise", |s| {
            run(s, "georeference", json!({"rotation": 13}));
            survey_at_zero(s);
        }),
        ("base_at_internal_origin", "warning", "500 mm", |s| {
            run(s, "coordinates", json!({"base": [300, 400, 0]}));
        }),
        ("base_height", "warning", "70000 mm", |s| {
            run(s, "georeference", json!({"height": 70_000}));
            survey_at_zero(s);
        }),
        ("survey_at_shared_zero", "info", "100000000", |s| {
            run(s, "coordinates", json!({"survey": [0, 0, 0]}));
        }),
        ("layers_same_crs", "warning", "EPSG:4326", |s| {
            plot(s, "world", None, json!({"source": "Invented Survey"}));
        }),
        ("layers_need_source", "error", "`nameless`", |s| {
            plot(s, "nameless", OWN, json!({"source": " "}));
        }),
    ];
    for (rule, severity, says, change) in breaks {
        let mut s = set_up();
        change(&mut s);
        let r = check(&mut s, rules());
        assert_eq!(broken(&r), [rule], "{r}");
        let f = &r["findings"][0];
        assert!(f["severity"] == severity && f["found"].as_str().unwrap().contains(says), "{rule}: {f}");
        assert!(f["fix"].as_str().is_some_and(|t| !t.is_empty()), "{f}");
        // What it says to type mends it.
        let typed = f["fix"].as_str().unwrap().split('`').nth(1).filter(|t| t.contains('{'));
        assert_eq!(typed.is_some(), !matches!(rule, "base_height" | "layers_same_crs" | "layers_need_source"), "{f}");
        if let Some(line) = typed {
            let mut mended = s.clone();
            mended.script(line).unwrap();
            assert!(!broken(&check(&mut mended, rules())).contains(&rule), "{line}");
        }
        // Left out, a rule says nothing.
        let mut fewer = rules();
        fewer.as_object_mut().unwrap().remove(rule);
        assert_eq!(check(&mut s, fewer)["findings"], json!([]), "{rule}");
    }
}

#[test]
fn true_north_is_compared_round_the_circle() {
    let mut s = placed(json!({"crs": "EPSG:7791", "rotation": 359.9}));
    let mut north = |angle: f64, tolerance: f64| {
        let r = check(&mut s, json!({"true_north": {"severity": "error", "angle": angle, "tolerance": tolerance}}));
        r["findings"].as_array().unwrap().is_empty()
    };
    assert!(north(0.1, 0.2) && north(-0.1, 0.0) && north(-0.2, 0.1) && north(359.9, 0.0) && north(180.0, 180.0));
    assert!(!north(0.2, 0.2) && !north(0.1, 0.19));
}

#[test]
fn without_a_map_system_the_rules_that_need_one_are_findings() {
    let mut s = set_up();
    plot(&mut s, "plots", OWN, json!({"source": "Invented Survey"}));
    run(&mut s, "georeference", json!({"crs": ""}));
    let r = check(&mut s, rules());
    assert_eq!(broken(&r), ["crs", "layers_same_crs"], "{r}");
    for f in r["findings"].as_array().unwrap() {
        assert!(f["found"].as_str().unwrap().contains("no map system") && f["fix"].as_str().unwrap().contains("location"), "{f}");
    }
    assert!(r["layers"][0]["says"].as_str().unwrap().contains("no map system"), "{r}");
    // A system that isn't an EPSG code can't be held against codes.
    run(&mut s, "georeference", json!({"crs": "Town grid"}));
    let r = check(&mut s, rules());
    assert_eq!(broken(&r), ["crs", "layers_same_crs"], "{r}");
    assert!(r["findings"][0]["found"].as_str().unwrap().contains("Town grid"), "{r}");
    // A project as it starts.
    let r = check(&mut Session::new(), rules());
    assert!(broken(&r).contains(&"crs") && r["layers"] == json!([]), "{r}");
}

#[test]
fn every_imported_drawing_is_listed_with_what_it_says_of_its_system() {
    let mut s = set_up();
    let own = plot(&mut s, "own", OWN, json!({"source": "Invented Survey"}));
    plot(&mut s, "grid", Some("EPSG:25832"), json!({"source": "Invented Survey"}));
    plot(&mut s, "world", None, json!({}));
    let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n10\n0\nENDSEC\n0\nEOF\n";
    let plain = run(&mut s, "import_cad", json!({"path": write("check", "detail.dxf", dxf), "name": "a detail"}));
    let again = run(&mut s, "import_cad", json!({"cad": "own"}));
    let r = check(&mut s, rules());
    let row = |name: &str| r["layers"].as_array().unwrap().iter().find(|l| l["cad"] == name).unwrap().clone();
    let says = |name: &str| row(name)["says"].as_str().unwrap().to_string();
    assert_eq!(r["layers"].as_array().unwrap().len(), 4, "{r}");
    assert_eq!(row("own")["ids"], json!([own["id"], again["id"]]), "one row for a drawing placed twice: {r}");
    assert!(says("grid").contains("one grid on two frames"), "{r}");
    assert!(row("world")["converted"] == true && row("world")["source"].is_null() && says("world").contains("converted"), "{r}");
    let cad = row("a detail");
    assert_eq!((&cad["kind"], &cad["ids"], &cad["file"]), (&json!("cad"), &json!([plain["id"]]), &json!("detail.dxf")), "{r}");
    assert!(says("a detail").contains("no declared") && cad.get("converted").is_none() && cad.get("source").is_none(), "{r}");
    // The plain drawing breaks nothing: it declares nothing to hold a rule against.
    assert_eq!(broken(&r), ["layers_same_crs", "layers_same_crs", "layers_need_source"], "{r}");
    assert_eq!(r["findings"][2]["cad"], "world", "{r}");
}

#[test]
fn a_map_drawn_for_another_system_or_left_behind_is_told() {
    let mut s = set_up();
    let id = plot(&mut s, "plots", OWN, json!({"source": "Invented Survey"}))["id"].clone();
    let same = json!({"layers_same_crs": {"severity": "error"}});
    run(&mut s, "georeference", json!({"crs": "EPSG:7792"}));
    let r = check(&mut s, same.clone());
    let found = r["findings"][0]["found"].as_str().unwrap();
    assert!(broken(&r) == ["layers_same_crs"] && found.contains("made for EPSG:7791") && found.contains("now in EPSG:7792"), "{r}");
    assert!(r["findings"][0]["ids"] == json!([id]) && r["layers"][0].get("off_mm").is_none(), "{r}");
    // Its grid by another name.
    run(&mut s, "georeference", json!({"crs": "EPSG:32632"}));
    let r = check(&mut s, same.clone());
    assert!(broken(&r) == ["layers_same_crs"] && r["findings"][0]["found"].as_str().unwrap().contains("decimetres"), "{r}");
    // The project's place changed under it: the row says how far off it stands.
    run(&mut s, "georeference", json!({"crs": "EPSG:7791", "eastings": EAST * 1000.0 + 3000.0}));
    let r = check(&mut s, same);
    assert_eq!(r["findings"], json!([]), "{r}");
    assert!((r["layers"][0]["off_mm"].as_f64().unwrap() - 3000.0).abs() < 1.0, "{r}");
    assert!(r["layers"][0]["says"].as_str().unwrap().contains("3000 mm"), "{r}");
}

#[test]
fn the_system_a_fix_names_is_the_one_the_project_s_numbers_are_in() {
    let fixes = |s: &mut Session, allowed: Value| -> Vec<String> {
        let r = check(s, json!({"crs": {"severity": "error", "allowed": allowed}, "layers_same_crs": {"severity": "error"}}));
        r["findings"].as_array().unwrap().iter().map(|f| f["fix"].as_str().unwrap().to_string()).collect()
    };
    // In zone 33, with its grid second in the list.
    let mut s = placed(json!({"crs": "EPSG:32633", "eastings": EAST * 1000.0, "northings": LOW * 1000.0}));
    let fix = fixes(&mut s, json!(["EPSG:7791", "EPSG:7792"]));
    assert!(fix.len() == 1 && fix[0].contains("\"crs\":\"EPSG:7792\""), "{fix:?}");
    // Its grid allowed on two frames, or not at all: which one isn't the check's to say, unless there is only one.
    for allowed in [json!([7791, 7792, 25833]), json!([7791, 27700])] {
        let fix = fixes(&mut s, allowed);
        assert!(fix[0].contains("one of those allowed") && fix[0].contains("EPSG:…"), "{fix:?}");
    }
    assert!(fixes(&mut s, json!([7791, 7791]))[0].contains("\"crs\":\"EPSG:7791\""));
    // No system, and the maps held were made for the second.
    let mut s = set_up();
    plot(&mut s, "plots", OWN, json!({}));
    run(&mut s, "georeference", json!({"crs": ""}));
    let fix = fixes(&mut s, json!([7792, 7791]));
    assert!(fix.len() == 2 && fix.iter().all(|f| f.contains("\"crs\":\"EPSG:7791\"")), "{fix:?}");
    let r = check(&mut s, json!({"layers_same_crs": {"severity": "error"}}));
    assert!(r["findings"][0]["fix"].as_str().unwrap().contains("EPSG:7791"), "with no rule on the system either: {r}");
    // Maps made for a system the rules don't allow say nothing of which it is.
    let fix = fixes(&mut s, json!([7792, 27700]));
    assert!(fix.iter().all(|f| f.contains("one of those allowed") && f.contains("EPSG:…")), "{fix:?}");
}

#[test]
fn a_map_whose_file_is_in_the_project_s_present_system_is_well() {
    let same = json!({"layers_same_crs": {"severity": "error"}});
    let mut s = set_up();
    plot(&mut s, "plots", Some("EPSG:32632"), json!({}));
    let r = check(&mut s, same.clone());
    assert_eq!(broken(&r), ["layers_same_crs"], "{r}");
    run(&mut s, "georeference", json!({"crs": "EPSG:32632"}));
    let r = check(&mut s, same.clone());
    assert_eq!(r["findings"], json!([]), "{r}");
    assert!(r["layers"][0]["says"].as_str().unwrap().contains("untouched"), "{r}");
    // On a third frame of the grid, the file's own is the one told, and bringing it in again would mend nothing.
    run(&mut s, "georeference", json!({"crs": "EPSG:25832"}));
    let r = check(&mut s, same.clone());
    let (found, fix) = (r["findings"][0]["found"].as_str().unwrap(), r["findings"][0]["fix"].as_str().unwrap());
    assert!(found.contains("the file is in EPSG:32632") && found.contains("the project in EPSG:25832"), "{r}");
    assert!(fix.contains("in EPSG:25832") && !fix.contains("again"), "{r}");
    // One converted from degrees was made for the frame it was drawn on, and stays converted.
    let mut s = set_up();
    plot(&mut s, "world", None, json!({}));
    run(&mut s, "georeference", json!({"crs": "EPSG:32632"}));
    let r = check(&mut s, same);
    let found = r["findings"][0]["found"].as_str().unwrap();
    assert!(found.contains("converted from EPSG:4326") && found.contains("now in EPSG:32632"), "{r}");
}

#[test]
fn what_lies_on_a_limit_is_well_whatever_the_arithmetic_leaves() {
    let mut s = placed(json!({"crs": "EPSG:7791", "height": 100.1, "rotation": 33.3, "eastings": 5e8, "northings": 1e8}));
    run(&mut s, "coordinates", json!({"base": [0, 0, 200.2]}));
    assert_ne!(s.model.site().to_shared([0.0, 0.0, 200.2])[2], 300.3, "the sum isn't exact, or this tests nothing");
    let height = |min: f64, max: f64| json!({"base_height": {"severity": "error", "min": min, "max": max}});
    assert_eq!(check(&mut s, height(300.3, 300.3))["findings"], json!([]));
    for (min, max) in [(300.31, 301.0), (300.0, 300.29)] {
        assert_eq!(broken(&check(&mut s, height(min, max))), ["base_height"]);
    }
    // The fix, typed as it is given, clears a rule that allows nothing.
    let zero = json!({"survey_at_shared_zero": {"severity": "error", "tolerance": 0}});
    let r = check(&mut s, zero.clone());
    let line = r["findings"][0]["fix"].as_str().unwrap().split('`').nth(1).unwrap().to_string();
    s.script(&line).unwrap();
    let r = check(&mut s, zero);
    assert_eq!(r["findings"], json!([]), "{line}: {r}");
}

#[test]
fn a_check_changes_nothing_and_is_no_undo_step() {
    let mut s = set_up();
    plot(&mut s, "world", None, json!({}));
    run(&mut s, "coordinates", json!({"base": [1, 2, 3]}));
    run(&mut s, "undo", json!({}));
    let (before, text) = (std::sync::Arc::clone(&s.model), s.model.to_json().unwrap());
    let steps = |s: &Session| (s.steps(false).len(), s.steps(true).len());
    let was = steps(&s);
    let path = write("check", "rules.json", rules().to_string());
    let r = check(&mut s, rules());
    assert_eq!(check(&mut s, json!(path)), r, "the file and the object give one reply");
    assert!(std::sync::Arc::ptr_eq(&before, &s.model) && s.model.to_json().unwrap() == text);
    assert_eq!(steps(&s), was, "nothing to undo, and the redo is still there");
    // So a session that may only read runs it, from a file too.
    s.read_only = Some("a test");
    assert_eq!((check(&mut s, rules()), check(&mut s, json!(path))), (r.clone(), r));
}

#[test]
fn a_check_goes_with_nothing_that_changes_the_project() {
    let mut s = set_up();
    for (key, v) in [
        ("base", json!([0, 0, 0])),
        ("survey", json!([0, 0, 0])),
        ("move", json!("system")),
        ("acquire", json!(100000)),
        ("reset", json!(true)),
    ] {
        let e = fails(&mut s, "coordinates", json!({"check": rules(), key: v}));
        assert!(e.contains(&format!("`{key}`")) && e.contains("only reads"), "{e}");
    }
    let r = run(&mut s, "coordinates", json!({"check": null}));
    assert!(r.get("findings").is_none() && r.get("active").is_some(), "null is no check: {r}");
}

#[test]
fn rules_that_can_t_be_used_say_what_to_fix() {
    let mut s = set_up();
    let north = |angle: Value, tolerance: Value| json!({"true_north": {"severity": "error", "angle": angle, "tolerance": tolerance}});
    let codes: Vec<u32> = (1..=1000).collect();
    for (bad, says) in [
        (json!(5), "a rules object"),
        (json!([]), "a rules object"),
        (json!(true), "a rules object"),
        (json!({"true_nort": {}}), "`true_nort`"),
        (json!({"crs": null}), "`crs`"),
        (json!({"crs": "EPSG:7791"}), "`crs`"),
        (json!({"crs": {"severity": "error"}}), "`crs`: `allowed`"),
        (json!({"crs": {"severity": "error", "allowed": []}}), "`allowed`"),
        (json!({"crs": {"severity": "error", "allowed": codes}}), "`allowed`"),
        (json!({"crs": {"severity": "error", "allowed": [7791, "UTM"]}}), "EPSG"),
        (json!({"crs": {"severity": "error", "allowed": [-1]}}), "EPSG"),
        (json!({"crs": {"severity": "error", "allowed": [0]}}), "EPSG"),
        (json!({"crs": {"severity": "error", "allowed": [4326]}}), "longitude and latitude"),
        (json!({"crs": {"severity": "error", "allowed": [7791, "EPSG:99999"]}}), "number 2 of `allowed` isn't a projected map system"),
        (json!({"crs": {"severity": "error", "allowed": [4978]}}), "number 1 of `allowed` isn't a projected map system"),
        (json!({"crs": {"allowed": [7791]}}), "`severity`"),
        (json!({"crs": {"allowed": [7791], "severity": "fatal"}}), "error, warning or info"),
        (json!({"crs": {"allowed": [7791], "severity": "error", "codes": 1}}), "`codes`"),
        (north(json!(12), json!(null)), "`tolerance`"),
        (north(json!(12), json!(f64::INFINITY)), "`tolerance`"),
        (north(json!(12), json!(-0.1)), "from 0"),
        (north(json!(12), json!(181)), "180"),
        (north(json!("12"), json!(1)), "`angle`"),
        (north(json!(f64::NAN), json!(1)), "`angle`"),
        (north(json!(1e300), json!(1)), "360"),
        (json!({"true_north": {"severity": "error", "angle": 12}}), "`tolerance`"),
        (json!({"base_at_internal_origin": true}), "`base_at_internal_origin`"),
        (json!({"base_at_internal_origin": {"severity": "error", "tolerance": -1}}), "from 0"),
        (json!({"survey_at_shared_zero": {"severity": "error", "tolerance": 1e300}}), "`tolerance`"),
        (json!({"base_height": {"severity": "error"}}), "`min`"),
        (json!({"base_height": {"severity": "error", "min": 2, "max": 1}}), "`min` is above `max`"),
        (json!({"base_height": {"severity": "error", "min": 1e300}}), "`min`"),
        (json!({"layers_same_crs": {"severity": "error", "tolerance": 1}}), "`tolerance`"),
    ] {
        let e = fails(&mut s, "coordinates", json!({"check": bad}));
        assert!(e.starts_with("coordinates: `check`") && e.contains(says), "{bad}: {e}");
    }
    assert_eq!(check(&mut s, json!({}))["checked"], json!([]), "no rules: the layers alone");
}

#[test]
fn a_rules_file_that_isn_t_one_is_refused_and_never_quoted() {
    let mut s = set_up();
    let file = |name: &str, text: &[u8]| write("check-files", name, text);
    let mut big = rules().to_string();
    big.push_str(&" ".repeat(crate::gis::check::MAX_FILE as usize));
    let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
    for (path, says) in [
        (file("syntax.json", b"{\n \"crs\": hidden-word\n}"), "line 2"),
        (file("text.json", b"\"hidden-word\""), "a JSON object"),
        (file("key.json", b"{\n\n \"hidden-word\": 1}"), "line 3"),
        (file("inner.json", b"{\"crs\": {\"severity\": \"error\", \"allowed\": [7791],\n \"hidden-word\": 1}}"), "line 2"),
        (file("value.json", b"{\"crs\": {\"severity\": \"hidden-word\", \"allowed\": [7791]}}"), "error, warning or info"),
        (file("code.json", b"{\"crs\": {\"severity\": \"error\", \"allowed\": [\"hidden-word\"]}}"), "EPSG"),
        (file("twice.json", b"{\"base_height\": {\"severity\": \"error\", \"min\": 5000},\n \"base_height\": {\"severity\": \"info\", \"min\": -1}}"), "line 2 is given twice"),
        (file("inner-twice.json", b"{\"base_height\": {\"severity\": \"error\",\n \"min\": 1,\n \"min\": 2}}"), "line 3 is given twice"),
        (file("stray-twice.json", b"{\"crs\": [{\"hidden-word\": 1,\n \"hidden-word\": 2}]}"), "line 2 is given twice"),
        // The key is one of another rule's, on line 1: it is named, being no secret.
        (
            file(
                "other.json",
                b"{\"base_at_internal_origin\": {\"severity\": \"info\", \"tolerance\": 5},\n \"base_height\": {\"severity\": \"info\", \"min\": 0, \"tolerance\": 5}}",
            ),
            "`base_height`: `tolerance` isn't one of its keys",
        ),
        // Two rules with the same stray key: the one told of has its own line.
        (
            file(
                "both.json",
                b"{\"true_north\": {\"severity\": \"info\", \"angle\": 0, \"tolerance\": 5, \"hidden-word\": 1},\n \"crs\": {\"severity\": \"info\", \"allowed\": [7791], \"hidden-word\": 1}}",
            ),
            "`crs`: a key on line 2",
        ),
        (file("infinite.json", b"{\"true_north\": {\"severity\": \"error\", \"angle\": 0, \"tolerance\": 1e999}}"), "isn't JSON"),
        (file("latin.json", b"{\"hidden-word\xe9\": 1}"), "UTF-8"),
        (file("big.json", big.as_bytes()), "holds more than"),
        (file("deep.json", deep.as_bytes()), "isn't JSON"),
        (file("empty.json", b""), "isn't JSON"),
        (file("hidden.txt", b"hidden-word"), ".json"),
        (dir("check-files").join("none.json").to_string_lossy().into_owned(), "none.json"),
        (String::new(), ".json"),
    ] {
        let e = fails(&mut s, "coordinates", json!({"check": path}));
        assert!(e.starts_with("coordinates: `check`") && e.contains(says), "{path}: {e}");
        assert!(!e.contains("hidden-word"), "what a file holds isn't told: {e}");
    }
    std::fs::create_dir_all(dir("check-files").join("folder.json")).unwrap();
    let e = fails(&mut s, "coordinates", json!({"check": dir("check-files").join("folder.json")}));
    assert!(e.contains("isn't a file"), "{e}");
    // A byte order mark, as Windows' editors write, is no error; nor is a path beside the project's file.
    file("marked.JSON", format!("\u{feff}{}", rules()).as_bytes());
    run(&mut s, "save", json!({"path": dir("check-files").join("p.bimcraft")}));
    assert_eq!(check(&mut s, json!("marked.JSON")), check(&mut s, rules()));
}

#[test]
fn a_check_reads_no_file_where_a_session_may_not() {
    use crate::central::{Replica, folder::Folder};
    use crate::cowork::{Place, place, run_for_guest};
    let mut s = set_up();
    let object = json!({"check": rules()});
    let file = json!({"check": write("check-fence", "rules.json", "hidden-word")});
    let want = run(&mut s, "coordinates", object.clone());
    // A guest's window reads its copy, and its own disk; what it sends the host reaches no file there.
    assert_eq!((place("coordinates", &object), place("coordinates", &file)), (Place::Here, Place::Here));
    assert_eq!(place("coordinates", &json!({"check": null, "base": [0, 0, 0]})), Place::Host);
    let mut guest = |p: &Value, edit| run_for_guest(&mut s, "Bo", "coordinates", p, crate::engine::MadeIn::default(), edit);
    for edit in [true, false] {
        assert_eq!(guest(&object, edit).unwrap(), want, "a guest who only looks checks too");
        let e = guest(&file, edit).unwrap_err();
        assert!(e.contains("host's machine") && e.contains("rules object") && !e.contains("hidden-word"), "{e}");
    }
    assert!(guest(&json!({"base": [0, 0, 0]}), false).is_err());
    let e = s.script_dry_run(&format!("coordinates {file}")).unwrap_err();
    assert!(e.contains("read a file") && !e.contains("hidden-word"), "{e}");
    s.script_dry_run(&format!("coordinates {object}")).unwrap();
    // On a central folder, the same.
    let root = tempfile::tempdir().unwrap();
    let folder = Folder::create_at(root.path(), (*s.model).clone()).unwrap();
    let mut replica = Replica::join_folder(&folder, "author").unwrap();
    assert_eq!(replica.run("coordinates", &object).unwrap(), want);
    assert_eq!(replica.pending(), "", "a check is nothing to send");
    let e = replica.run("coordinates", &file).unwrap_err();
    assert!(e.contains("central folder") && e.contains("rules object") && !e.contains("hidden-word"), "{e}");
    // A script there may still take a drawing it made for `acquire`.
    let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n10\n0\nENDSEC\n0\nEOF\n";
    let path = write("check-fence", "d.dxf", dxf);
    replica.script(&format!("@d = import_cad {}\ncoordinates {{\"acquire\": \"@d\"}}", json!({"path": path}))).unwrap();
}
