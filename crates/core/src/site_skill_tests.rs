//! The skill an agent sets a site up by (`skills/bimcraft-site-context/SKILL.md`), run as it is written: every command line of
//! it, in order, on made-up files, and every name it gives a reply's field by. So it can't say what the engine no longer does.
//! The place is invented: round numbers on the grid.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::engine::Session;
use crate::geo::{Bbox, GeoSource, Reply};
use crate::gis_tests::{collection, dbf, feature, shp, shp_parts, square};
use crate::model::Element;

const SKILL: &str = include_str!("../../../skills/bimcraft-site-context/SKILL.md");
/// The folder the skill's lines read from and write to: the test's own instead.
const FOLDER: &str = "/data/site";
/// The skill's known point on the map, metres.
const EAST: f64 = 500_020.0;
const NORTH: f64 = 5_538_650.0;
/// What the skill names that isn't a command, a parameter or a reply's field: the MCP server, its tools and a parameter of one.
const TOOLS: [&str; 5] = ["bimcraft", "execute", "script", "list_commands", "atomic"];

/// The command lines of `skill`, in order: those of its blocks marked `bimcraft`.
fn command_lines(skill: &str) -> Vec<&str> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in skill.lines() {
        match line.strip_prefix("```") {
            Some(kind) => inside = kind == "bimcraft",
            None if inside && !line.trim().is_empty() => out.push(line),
            None => {}
        }
    }
    out
}

/// What `skill` writes between backticks outside its blocks.
fn spans(skill: &str) -> Vec<&str> {
    let mut inside = false;
    let prose = skill.lines().filter(|l| {
        let fence = l.starts_with("```");
        inside ^= fence;
        !fence && !inside
    });
    prose.flat_map(|l| l.split('`').skip(1).step_by(2)).collect()
}

/// The words of `text` a key could be.
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).map(String::from)
}

fn keys(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(o) => o.iter().for_each(|(k, v)| {
            out.insert(k.clone());
            keys(v, out);
        }),
        Value::Array(a) => a.iter().for_each(|v| keys(v, out)),
        _ => {}
    }
}

/// The names in `skill`'s prose that are in none of `known`, and any command it writes with its JSON where no test runs it.
fn drifted<'a>(skill: &'a str, known: &BTreeSet<String>) -> Vec<&'a str> {
    let name = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    let command = |t: &str| t.split_once(" {").is_some_and(|(id, _)| crate::commands::ALL.iter().any(|c| c.id == id));
    spans(skill).into_iter().filter(|t| command(t) || (name(t) && !known.contains(*t))).collect()
}

/// Fails unless the skill says `words`, wherever its lines break: beside a test of what they warn of, so neither goes alone.
fn says(words: &str) {
    let text = SKILL.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(text.contains(words), "the skill no longer says: {words}");
}

/// A fetcher that gives the made-up buildings and notes that it was asked.
struct Fake(String, Mutex<usize>);

impl GeoSource for Fake {
    fn overpass(&self, _: &Bbox, _: &str) -> Result<Reply, String> {
        *self.1.lock().unwrap() += 1;
        Ok(Reply { text: self.0.clone(), cached: false })
    }

    fn attribution(&self, _: &str) -> String {
        "Data (c) OpenStreetMap contributors (ODbL)".into()
    }
}

/// Two buildings, one with no height in the data, and round them a street, a stream and a park.
fn buildings() -> String {
    let house = |id: u32, lon: f64, tags: Value| {
        let at = |dx: f64, dy: f64| json!({"lon": lon + dx, "lat": 50.0004 + dy});
        let ring = [at(0.0, 0.0), at(0.0002, 0.0), at(0.0002, 0.0001), at(0.0, 0.0001), at(0.0, 0.0)];
        json!({"type": "way", "id": id, "geometry": ring, "tags": tags})
    };
    let line = |id: u32, lat: f64, tags: Value| json!({"type": "way", "id": id, "tags": tags, "geometry": [{"lon": 9.0, "lat": lat}, {"lon": 9.001, "lat": lat}]});
    let ways = [
        house(1, 9.0002, json!({"building": "house", "height": "9"})),
        house(2, 9.0006, json!({"building": "yes"})),
        line(3, 50.0003, json!({"highway": "residential"})),
        line(4, 50.0006, json!({"waterway": "stream"})),
        house(5, 9.0009, json!({"leisure": "park"})),
    ];
    json!({"version": 0.6, "elements": ways}).to_string()
}

/// A DXF of a rectangle's four sides, its lower left corner at `e`, `n`; `insunits` is the unit its header names.
fn rectangle(insunits: Option<u8>, (e, n): (f64, f64), (wide, deep): (f64, f64)) -> String {
    let head = insunits.map_or_else(String::new, |u| format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{u}\n0\nENDSEC\n"));
    let edge = |a: (f64, f64), b: (f64, f64)| format!("0\nLINE\n8\nplot\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n", a.0, a.1, b.0, b.1);
    let corners = [(e, n), (e + wide, n), (e + wide, n + deep), (e, n + deep), (e, n)];
    let edges: String = corners.windows(2).map(|w| edge(w[0], w[1])).collect();
    format!("{head}0\nSECTION\n2\nENTITIES\n{edges}0\nENDSEC\n0\nEOF\n")
}

/// The files the skill's lines name, in `dir`.
fn made_up_files(dir: &Path) {
    let write = |name: &str, bytes: &[u8]| std::fs::write(dir.join(name), bytes).unwrap();
    let plot = |dx: f64, dy: f64, using: &str| feature(json!({"use": using}), "Polygon", square(EAST + dx, NORTH + dy, 25.0));
    let parcels = [plot(-20.0, -10.0, "housing"), plot(10.0, -10.0, "housing"), plot(40.0, -10.0, "park")];
    write("parcels.geojson", collection(Some("EPSG:25832"), parcels.to_vec()).as_bytes());

    let road = |dy: f64| shp_parts(3, Some(&[0]), &[[EAST - 30.0, NORTH + dy], [EAST + 80.0, NORTH + dy]], &[]);
    write("roads.shp", &shp(3, &[road(-15.0), road(20.0)]));
    let rows: [(bool, &[&[u8]]); 2] = [(false, &[b"street"]), (false, &[b"track"])];
    write("roads.dbf", &dbf(0, &[(b"class", b'C', 10, 0)], &rows));

    let (e, n) = (EAST, NORTH);
    write("survey.dxf", rectangle(None, (e, n), (20.0, 12.0)).as_bytes());

    write("buildings.json", buildings().as_bytes());

    let spots = [(-30.0, -20.0, 118.0), (80.0, -20.0, 118.5), (80.0, 40.0, 119.5), (-30.0, 40.0, 119.0)];
    let spots: String = spots.iter().zip(1..).map(|((x, y, z), i)| format!("<P id=\"{i}\">{} {} {z}</P>", n + y, e + x)).collect();
    let ground = format!(
        "<?xml version=\"1.0\"?><LandXML xmlns=\"http://www.landxml.org/schema/LandXML-1.2\" version=\"1.2\">\
         <Units><Metric linearUnit=\"meter\"/></Units><CoordinateSystem epsgCode=\"25832\"/><Surfaces><Surface name=\"Ground\">\
         <Definition surfType=\"TIN\"><Pnts>{spots}</Pnts><Faces><F>1 2 3</F><F>1 3 4</F></Faces></Definition></Surface></Surfaces></LandXML>"
    );
    write("ground.xml", ground.as_bytes());

    // A plane that falls to the south, a cell every 5 m, over more than the ground asked for.
    let cells = |row: u32| (0..40).map(|_| format!("{:.2} ", 119.0 - 0.02 * f64::from(row))).collect::<String>() + "\n";
    let grid: String = (0..40).map(cells).collect();
    let head = format!("ncols 40\nnrows 40\nxllcenter {}\nyllcenter {}\ncellsize 5\nNODATA_value -9999\n", e - 100.0, n - 100.0);
    write("terrain.asc", format!("{head}{grid}").as_bytes());

    let contour = |dy: f64, z: f64| feature(json!({}), "LineString", json!([[e - 30.0, n + dy, z], [e + 80.0, n + dy, z]]));
    let contours = vec![contour(-20.0, 118.0), contour(10.0, 118.5), contour(40.0, 119.5)];
    write("contours.geojson", collection(Some("EPSG:25832"), contours).as_bytes());
}

/// The skill's lines run in one script, all or nothing as it asks, on a new project and the made-up files in `dir`: each line with its reply.
fn run_skill(dir: &Path) -> (Session, Vec<(&'static str, Value)>, usize) {
    made_up_files(dir);
    let here = dir.to_string_lossy().replace('\\', "/");
    let lines = command_lines(SKILL);
    let fake = Arc::new(Fake(buildings(), Mutex::default()));
    let mut s = Session::new();
    s.geo = Some(fake.clone());
    let replies = s.script_atomic(&lines.join("\n").replace(FOLDER, &here)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(replies.len(), lines.len());
    let asked = *fake.1.lock().unwrap();
    (s, lines.into_iter().zip(replies).collect(), asked)
}

/// The replies to the lines that hold `part`, in order.
fn replies<'a>(ran: &'a [(&str, Value)], part: &str) -> Vec<&'a Value> {
    ran.iter().filter(|(line, _)| line.contains(part)).map(|(_, r)| r).collect()
}

#[test]
fn every_line_of_the_site_skill_runs_and_does_what_it_says() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, ran, asked) = run_skill(dir.path());

    // An unplaced project reads as the skill says, and `Internal` is the active location's name.
    let first = &ran[0].1;
    assert_eq!((&first["crs"], &first["georeference"], &first["active"]), (&json!(null), &json!(null), &json!("Internal")), "{first}");
    let systems = replies(&ran, "search")[0]["places"][0]["systems"].as_array().unwrap();
    assert!(systems.iter().any(|v| v["code"] == 25832), "{systems:?}");

    // The known point has the surveyor's numbers, and the Survey Point stands on it.
    let point = &replies(&ran, "convert_coordinates")[0]["points"][0];
    for (got, want) in point.as_array().unwrap().iter().zip([500_020_000.0, 5_538_650_000.0, 118_500.0]) {
        assert!((got.as_f64().unwrap() - want).abs() < 0.01, "{point}");
    }
    let now = s.execute("coordinates", &json!({})).unwrap();
    assert_eq!((&now["survey"]["internal"], &now["locations"].as_object().unwrap().len()), (&json!([12000.0, 8000.0, 0.0]), &1), "{now}");
    assert!(now["survey"]["wgs84"].is_array() && now["georeference"]["vertical_datum"] == "DHHN2016", "{now}");

    // Every map came in with its own numbers and its source, on the building.
    for r in [replies(&ran, "parcels.geojson")[0], replies(&ran, "roads.shp")[0]] {
        assert_eq!((&r["map"]["converted"], &r["map"]["file_crs"]["code"], r.get("notes")), (&json!(false), &json!(25832), None), "{r}");
        assert_eq!(r["map"]["licence"], "CC BY 4.0", "{r}");
    }
    assert_eq!(replies(&ran, "parcels.geojson")[0]["map"]["fields"], json!(["use"]));
    let plot = replies(&ran, "survey.dxf")[0];
    assert!(plot["extents"][0].as_array().unwrap().iter().all(|v| v.as_f64().unwrap().abs() < 20_000.0), "{plot}");

    // OpenStreetMap: the fetch asked once, and the file of the same buildings updated them.
    let (fetched, read) = (replies(&ran, "fetch_osm")[0], replies(&ran, "import_osm")[0]);
    assert_eq!((asked, &fetched["made"], &fetched["defaulted_height"]), (1, &json!(2), &json!(1)), "{fetched}");
    assert_eq!((&read["made"], &read["updated"], &read["skipped"]), (&json!(0), &json!(2), &json!(0)), "{read}");
    assert!([fetched, read].iter().all(|r| r["attribution"].as_str().unwrap().contains("OpenStreetMap contributors")));
    // What is round them: one drawing, which the second import drew again with what it asked for and no more.
    says("holds only the classes the last import asked for");
    let (first, again) = (&fetched["context"], &read["context"]);
    assert_eq!((&first["updated"], &again["updated"], &first["id"]), (&json!(false), &json!(true), &again["id"]), "{first} {again}");
    let counts = |c: &Value| ["roads", "water", "green"].map(|k| c["features"][k].as_u64());
    assert_eq!((counts(first), counts(again)), ([Some(1); 3], [Some(1), Some(1), None]), "{first} {again}");

    // The layers hidden everywhere and in one view.
    says("with `view` also `shown_in_view`, which is the one to read for that view");
    let layers = replies(&ran, "cad_layers");
    let shown = |r: &Value, name: &str, key: &str| r["layers"].as_array().unwrap().iter().find(|l| l["name"] == name).unwrap()[key].clone();
    assert_eq!((shown(layers[0], "park", "shown"), shown(layers[1], "park", "shown")), (json!(true), json!(false)));
    assert_eq!((shown(layers[2], "track", "shown"), shown(layers[2], "track", "shown_in_view")), (json!(true), json!(false)));

    // The ground, each way, from 118 to 119.5 m with the site's elevation, 118.5 m, taken off by the import.
    let (told, surface) = (replies(&ran, "landxml_info")[0], &replies(&ran, "landxml_import")[0]["surfaces"][0]);
    assert_eq!(
        (&told["crs"]["epsg"], &surface["category"], &surface["top"]),
        (&json!("25832"), &json!("toposolid"), &json!([-500.0, 1000.0]))
    );
    // It says nothing of what its heights are measured from, so the skill has the user asked.
    says("A LandXML's reply has no `heights`");
    let landxml = replies(&ran, "landxml_import")[0];
    assert!(!told.to_string().contains("\"heights\"") && !landxml.to_string().contains("\"heights\""), "{landxml}");
    let ground = replies(&ran, "Existing ground")[0];
    assert_eq!(
        (&replies(&ran, "@contours =")[0]["elevations"]["count"], &ground["top"]),
        (&json!(3), &json!([-500.0, 1000.0])),
        "{ground}"
    );
    let grounds: Vec<(f64, f64)> = [surface, ground]
        .iter()
        .map(|g| match s.model.elements.get(g["id"].as_u64().unwrap()) {
            Some(Element::Toposolid(t)) => s.model.toposolid_range(t),
            e => panic!("{e:?}"),
        })
        .collect();
    assert!(grounds.iter().all(|(lo, hi)| (lo + 500.0).abs() < 0.1 && (hi - 1000.0).abs() < 0.1), "{grounds:?}");

    // The elevation grid: 70 m by 40 m of it, every cell of it on the ground, its heights unchecked.
    let grid = replies(&ran, "terrain.asc")[0];
    assert_eq!((&grid["area_m2"], &grid["grid"]["step"], &grid["grid"]["holes"]), (&json!(2800.0), &json!(1), &json!(0)), "{grid}");
    assert!(grid["grid"]["largest_error"].as_f64().unwrap() < 0.02 && grid["notes"] == json!([]), "{grid}");
    let top: Vec<f64> = grid["top"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert!(top[0] > -400.0 && top[1] < 500.0 && top[0] < top[1], "{grid}");
    for r in [grid, ground] {
        assert_eq!(r["heights"], "as in the file; reference unverified", "{r}");
    }

    // The check: nothing but that OpenStreetMap's degrees were converted, each map where its coordinates put it, the DXF a plain drawing.
    let check = replies(&ran, "severity")[0];
    assert_eq!(check["checked"].as_array().unwrap().len(), 5, "{check}");
    let maps: Vec<&Value> = check["layers"].as_array().unwrap().iter().filter(|l| l["kind"] == "map").collect();
    says("`layers_same_crs` always finds the OpenStreetMap drawing");
    let found: Vec<_> = check["findings"].as_array().unwrap().iter().map(|f| (&f["rule"], &f["cad"])).collect();
    assert_eq!(found, [(&json!("layers_same_crs"), &json!("OpenStreetMap"))], "{check}");
    assert_eq!((maps.len(), check["layers"].as_array().unwrap().len()), (4, 5), "{check}");
    assert!(maps.iter().all(|l| l["off_mm"].as_f64().unwrap() < 0.01), "{check}");

    let picture = tiny_skia::Pixmap::decode_png(&std::fs::read(dir.path().join("plan.png")).unwrap()).unwrap();
    assert!(picture.pixels().iter().any(|p| (p.red(), p.green(), p.blue()) != (255, 255, 255)));
}

#[test]
fn every_name_the_site_skill_gives_is_a_command_a_parameter_or_a_reply_s_field() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, ran, _) = run_skill(dir.path());
    let mut known: BTreeSet<String> = TOOLS.map(String::from).into();
    known.extend(crate::commands::ALL.iter().map(|c| c.id.to_string()));
    for (line, reply) in &ran {
        keys(reply, &mut known);
        let line = line.split_once(" = ").map_or(*line, |(_, l)| l);
        let id = line.split(' ').next().unwrap_or_default();
        known.extend(words(crate::commands::ALL.iter().find(|c| c.id == id).unwrap().params));
    }
    // No line of the skill undoes, but its notes on undo read the reply.
    keys(&s.execute("undo", &json!({})).unwrap(), &mut known);
    assert_eq!(drifted(SKILL, &known), [""; 0]);
    // And the check itself sees a name that isn't one, and a command written where nothing runs it.
    let wrong = "Read `off_mm`, `offset_metres`.\n```bimcraft\n`x`\n```\nThen `location {\"name\": \"A\"}`";
    assert_eq!(drifted(wrong, &known), ["offset_metres", "location {\"name\": \"A\"}"]);
}

#[test]
fn what_the_site_skill_warns_of_is_so() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, ran, _) = run_skill(dir.path());
    let bring = |s: &mut Session, name: &str, crs: Option<&str>, shape: Value| {
        let path = dir.path().join(name);
        std::fs::write(&path, collection(crs, vec![shape])).unwrap();
        s.execute("import_cad", &json!({"path": path.to_string_lossy()}))
    };
    let mark = |x: f64, y: f64| feature(json!({}), "Point", json!([x, y]));

    // No fetch without a network, and nothing changed.
    s.geo = None;
    let before = s.model.to_json().unwrap();
    let e = s.execute("fetch_osm", &json!({"radius": 300})).unwrap_err();
    assert!(e.contains("no network access") && e.contains("import_osm") && s.model.to_json().unwrap() == before, "{e}");

    // The replies to a map, as its table has them.
    let r = bring(&mut s, "same.geojson", Some("EPSG:32632"), mark(EAST, NORTH)).unwrap();
    assert!(r["map"]["converted"] == false && r["map"]["file_crs"] != r["map"]["site_crs"], "{r}");
    assert!(r["notes"][0].as_str().unwrap().contains("nothing was corrected"), "{r}");
    let r = bring(&mut s, "degrees.geojson", None, mark(9.0003, 50.0002)).unwrap();
    assert!(r["map"]["converted"] == true && r["notes"][0].as_str().unwrap().contains("converted to EPSG:25832"), "{r}");
    let e = bring(&mut s, "other.geojson", Some("EPSG:25833"), mark(EAST, NORTH)).unwrap_err();
    assert!(e.contains("EPSG:25833") && e.contains("EPSG:25832") && e.contains("doesn't convert between them"), "{e}");
    let e = bring(&mut s, "unsaid.geojson", None, mark(EAST, NORTH)).unwrap_err();
    assert!(e.contains("doesn't say what map system it is in") && e.contains("`crs`"), "{e}");
    let e = bring(&mut s, "far.geojson", None, mark(9.0, 20.0)).unwrap_err();
    assert!(e.contains(" km from the project's origin"), "{e}");

    // Heights are told as unverified; a points file on a national grid lands by its coordinates.
    let r = replies(&ran, "@contours =")[0];
    assert_eq!(r["map"]["heights"], "as in the file; reference unverified", "{r}");
    let points = format!("{EAST},{NORTH},118\n{},{NORTH},118\n{EAST},{},119\n", EAST + 9.0, NORTH + 9.0);
    says("with `position` `shared`: without it the points' middle goes on the origin and their place is lost");
    let r = s.execute("toposolid_import", &json!({"text": points, "position": "shared"})).unwrap();
    let Some(Element::Toposolid(t)) = s.model.elements.get(r["id"].as_u64().unwrap()) else { panic!("{r}") };
    // The known point is the corner of the building the skill put it on.
    assert!(r["top"] == json!([-500.0, 500.0]) && t.boundary.iter().any(|p| p.dist(crate::geom::P2(12_000.0, 8_000.0)) < 0.01), "{r}");
    let r = s.execute("toposolid_import", &json!({"text": points})).unwrap();
    assert_eq!(r["top"], json!([0.0, 1000.0]), "{r}");
    // A plain drawing's heights stay the project's own.
    says("It is not taken off a DXF's");
    let path = crate::cad_tests::file("skill", "survey.dxf", &crate::cad_tests::survey(true));
    let cad = s.execute("import_cad", &json!({"path": path, "name": "levels"})).unwrap();
    let r = s.execute("toposolid_import", &json!({"import": cad["id"]})).unwrap();
    assert_eq!(r["top"], json!([2_881_000.0, 2_885_000.0]), "{r}");
    // A grid without a .prj is asked for its system; a coarser step is lighter.
    let grid = dir.path().join("terrain.asc");
    let e = s.execute("toposolid_import", &json!({"file": grid.to_string_lossy()})).unwrap_err();
    assert!(e.contains("`crs`"), "{e}");
    let mut points = |step: u32| {
        s.execute("toposolid_import", &json!({"file": grid.to_string_lossy(), "crs": 25832, "step": step})).unwrap()["points"]
            .as_u64()
            .unwrap()
    };
    assert!(points(2) < points(1));

    // Another name than the active one's makes a second location, and the project stays where it was.
    let was = s.model.site().clone();
    s.execute("location", &json!({"name": "Site", "east": 0, "north": 0})).unwrap();
    assert_eq!(s.model.site(), &was);

    // A location changed after the maps came in leaves them behind; deleted and brought in again, one is back.
    s.execute("location", &json!({"name": "Internal", "shift": [2000, 0, 0]})).unwrap();
    let off = |s: &mut Session| {
        let r = s.execute("coordinates", &json!({"check": {}})).unwrap();
        r["layers"].as_array().unwrap().iter().find(|l| l["cad"] == "parcels").unwrap()["off_mm"].as_f64().unwrap()
    };
    assert!((off(&mut s) - 2000.0).abs() < 0.01);
    s.execute("delete", &json!({"ids": [replies(&ran, "parcels.geojson")[0]["id"]]})).unwrap();
    s.execute("import_cad", &json!({"path": dir.path().join("parcels.geojson").to_string_lossy()})).unwrap();
    assert!(off(&mut s) < 0.01);
}

#[test]
fn what_the_site_skill_says_of_undo_and_scripts_is_so() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, ran, _) = run_skill(dir.path());
    let missing = json!({"path": dir.path().join("missing.geojson").to_string_lossy()});

    // An error and a command that only reads make no step, so undo takes back the good one before them.
    says("Use `undo` only when such a command succeeded and its reply is wrong");
    says("A command that gave an error, or that only reads, made no step: `undo` would take back the good one before it.");
    let was = s.model.site().clone();
    s.execute("location", &json!({"name": "Internal", "shift": [2000, 0, 0]})).unwrap();
    s.execute("import_cad", &missing).unwrap_err();
    s.execute("coordinates", &json!({"check": {}})).unwrap();
    s.execute("cad_layers", &json!({"id": replies(&ran, "parcels.geojson")[0]["id"]})).unwrap();
    let undone = s.execute("undo", &json!({})).unwrap();
    let location = crate::commands::ALL.iter().find(|c| c.id == "location").unwrap();
    assert_eq!((&undone["undone"], s.model.site()), (&json!(location.label), &was), "{undone}");

    // A script: all or nothing, it can be run again once corrected; line by line, what it did is in the way and its id untold.
    says("Give `script` `atomic` true");
    let (path, missing) = (dir.path().join("trees.geojson"), format!("import_cad {missing}"));
    std::fs::write(&path, collection(Some("EPSG:25832"), vec![feature(json!({}), "Point", json!([EAST, NORTH]))])).unwrap();
    let trees = format!("import_cad {}", json!({"path": path.to_string_lossy()}));
    let (before, wrong) = (s.model.to_json().unwrap(), format!("{trees}\n{missing}"));
    let e = s.script_atomic(&wrong).unwrap_err();
    assert!(e.starts_with("line 2 (import_cad)") && s.model.to_json().unwrap() == before, "{e}");
    s.script_atomic(&trees).unwrap();
    assert_eq!(s.execute("undo", &json!({})).unwrap()["undone"], "Script");
    assert_eq!(s.script(&wrong).unwrap_err(), e);
    let e = s.script(&trees).unwrap_err();
    assert!(e.contains("already holds a CAD drawing named `trees`"), "{e}");
}

#[test]
fn what_the_site_skill_says_of_units_is_so() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _, _) = run_skill(dir.path());
    let bring = |s: &mut Session, name: &str, text: String, more: Value| {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        let mut p = json!({"path": path.to_string_lossy()});
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        s.execute("import_cad", &p)
    };
    let (shared, in_metres) = (json!({"position": "shared"}), json!({"position": "shared", "units": "m"}));
    let extents = |r: &Value| -> Vec<f64> {
        r["extents"].as_array().unwrap().iter().flat_map(|p| p.as_array().unwrap()).map(|v| v.as_f64().unwrap()).collect()
    };
    let near = |r: &Value| extents(r).iter().all(|v| v.abs() < 40_000.0);

    // A DXF whose file names its unit needs none given; the wrong one lands too far off, and the error's own way out is not to be taken.
    says("Give `units` only when the file names none or a wrong one");
    says("the wrong unit or map system: do not take its advice to use `acquire`");
    let in_mm = || rectangle(Some(4), (EAST * 1000.0, NORTH * 1000.0), (20_000.0, 12_000.0));
    let e = bring(&mut s, "mm.dxf", in_mm(), in_metres.clone()).unwrap_err();
    assert!(e.contains("mm from the internal origin") && e.contains("acquire: true"), "{e}");
    let r = bring(&mut s, "mm.dxf", in_mm(), shared.clone()).unwrap();
    assert!(near(&r) && r["unit"] == "mm", "{r}");

    // On a grid in feet, the wrong unit is taken with nothing but `unit` and `extents` to tell it by.
    says("Read `unit` and `extents` in the reply");
    let mut s = Session::new();
    s.execute("location", &json!({"name": "Internal", "crs": "EPSG:2263"})).unwrap();
    let foot = 1_200_000.0 / 3937.0;
    let (e, n) = (990_000.0, 200_000.0);
    s.execute("specify_coordinates", &json!({"at": [0, 0, 0], "east": e * foot, "north": n * foot, "elevation": 0})).unwrap();
    let in_feet = || rectangle(Some(2), (e, n), (60.0, 40.0));
    let r = bring(&mut s, "wrong.dxf", in_feet(), in_metres).unwrap();
    assert!(r["unit"] == "m (its file says ft)" && r.get("notes").is_none() && r.get("warning").is_none(), "{r}");
    assert!(extents(&r)[0] > 600_000_000.0, "{r}");
    let r = bring(&mut s, "right.dxf", in_feet(), shared).unwrap();
    assert!(r["unit"] == "ft" && near(&r), "{r}");

    // A map's numbers are in its grid's unit, its heights metres whatever that is.
    says("a map file's coordinates are in its map system's unit");
    says("its heights are always read as metres");
    let crs = &s.execute("coordinates", &json!({})).unwrap()["crs"];
    assert!(crs["unit"].as_str().unwrap().contains("foot") && (crs["to_meter"].as_f64().unwrap() * 1000.0 - foot).abs() < 1e-6, "{crs}");
    let line = feature(json!({}), "LineString", json!([[e, n, 50.0], [e + 100.0, n, 60.0]]));
    let r = bring(&mut s, "feet.geojson", collection(Some("EPSG:2263"), vec![line]), json!({})).unwrap();
    let x = extents(&r);
    assert!((x[2] - x[0] - 100.0 * foot).abs() < 1.0, "{r}");
    assert!(r["elevations"].to_string().contains("60000") && r["notes"].to_string().contains("heights are read as metres"), "{r}");
}

#[test]
fn what_the_site_skill_says_a_changed_location_leaves_behind_is_so() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, ran, _) = run_skill(dir.path());
    let id = |part: &str| replies(&ran, part)[0]["id"].as_u64().unwrap();
    let ground = replies(&ran, "landxml_import")[0]["surfaces"][0]["id"].as_u64().unwrap();
    let grounds = |s: &Session| match s.model.elements.get(ground) {
        Some(Element::Toposolid(t)) => s.model.toposolid_range(t),
        e => panic!("{e:?}"),
    };
    let masses = |s: &Session| -> Vec<_> {
        s.model.elements.values().filter_map(|e| if let Element::Mass(m) = e { Some(json!(m)) } else { None }).collect()
    };
    let check = |s: &mut Session| s.execute("coordinates", &json!({"check": {}})).unwrap();
    says("`off_mm` is in plan, and for maps only");
    says("After any change of the location, height included");

    // Another height: the maps are where they were in plan, and nothing says the ground is not at its height.
    let (was, stood) = (grounds(&s), masses(&s));
    assert_eq!(stood.len(), 2);
    s.execute("location", &json!({"name": "Internal", "shift": [0, 0, 3000]})).unwrap();
    let r = check(&mut s);
    let maps: Vec<&Value> = r["layers"].as_array().unwrap().iter().filter(|l| l["kind"] == "map").collect();
    assert!(maps.len() == 4 && maps.iter().all(|l| l["off_mm"].as_f64().unwrap() < 0.01) && r["findings"] == json!([]), "{r}");
    assert_eq!(grounds(&s), was);

    // Another place: the DXF, the ground and the buildings stay too, and the check lists drawings alone, the DXF with no `off_mm`.
    let drawn = s.model.cad_box(id("survey.dxf"));
    s.execute("location", &json!({"name": "Internal", "shift": [2000, 0, 0]})).unwrap();
    let r = check(&mut s);
    let layers = r["layers"].as_array().unwrap();
    assert!(layers.len() == 5 && layers.iter().all(|l| l["cad"].is_string()), "{r}");
    assert!(layers.iter().find(|l| l["kind"] == "cad").unwrap().get("off_mm").is_none(), "{r}");
    assert_eq!((s.model.cad_box(id("survey.dxf")), masses(&s)), (drawn, stood.clone()));

    // The same buildings brought in again are moved, not doubled, and what is round them only when it is asked for.
    says("`import_osm` or `fetch_osm` run again moves the same buildings, and the drawing round them when `context` is given again");
    let osm = |s: &mut Session| {
        let r = check(s);
        let of = |l: &&Value| l["cad"].as_str().is_some_and(|c| c.starts_with("OpenStreetMap"));
        let found: Vec<f64> = r["layers"].as_array().unwrap().iter().filter(of).map(|l| l["off_mm"].as_f64().unwrap()).collect();
        assert_eq!(found.len(), 1, "{r}");
        found[0]
    };
    let mut again = json!({"path": dir.path().join("buildings.json").to_string_lossy()});
    let r = s.execute("import_osm", &again).unwrap();
    assert!(r["updated"] == 2 && masses(&s).len() == 2 && masses(&s) != stood, "{r}");
    assert!((osm(&mut s) - 2000.0).abs() < 1.0);
    again["context"] = json!(["roads", "water"]);
    s.execute("import_osm", &again).unwrap();
    assert!(osm(&mut s) < 1.0);
}

#[test]
fn the_site_skill_names_itself_and_leaves_scripts_to_the_other() {
    let front = SKILL.strip_prefix("---\nname: bimcraft-site-context\ndescription: ").and_then(|s| s.split_once("\n---\n")).unwrap().0;
    assert!(!front.contains('\n') && front.len() <= 1024 && !front.contains(": "), "one line of plain YAML: {front}");
    assert!(front.contains("Use when") && front.contains("Not for writing scripts") && front.contains("bimcraft-pyaddins"), "{front}");
}
