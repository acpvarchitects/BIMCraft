//! Release benchmarks for imported stone linework, its records and the floor plan cache.

use super::{Curve, Element, Id, MAX_POINTS, Model, P2, Session, Value, json, linework, run};
use crate::dxf::Shape;
use crate::graphics::Look;
use crate::render::{self, View};
use crate::view3d::{Scene, gpu::Mesh};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

struct Fixture {
    case: String,
    dxf: PathBuf,
    out: PathBuf,
    width: i32,
}

impl Fixture {
    fn new() -> Self {
        let case = std::env::var("BIMCRAFT_STONE_CASE").expect("set BIMCRAFT_STONE_CASE to small, bay, facade, arc or arc_facade");
        let (file, width) = match case.as_str() {
            "small" => ("small.dxf", 4000),
            "bay" | "arc" => ("bay.dxf", 4000),
            "facade" | "arc_facade" => ("facade.dxf", 16000),
            _ => panic!("unknown stone benchmark case {case}"),
        };
        let dxf =
            PathBuf::from(std::env::var_os("BIMCRAFT_STONE_DIR").expect("set BIMCRAFT_STONE_DIR to the DXF fixture directory")).join(file);
        let out = PathBuf::from(std::env::var_os("BIMCRAFT_STONE_OUT").expect("set BIMCRAFT_STONE_OUT to the per-case output directory"));
        fs::create_dir_all(&out).unwrap();
        Self { case, dxf, out, width }
    }

    fn start(&self, metric: &str) -> Instant {
        eprintln!("STONE_STAGE {} {metric}", self.case);
        Instant::now()
    }

    fn metric(&self, metric: &str, ms: f64, mut details: Value) {
        details["case"] = json!(self.case);
        details["metric"] = json!(metric);
        details["ms"] = json!(ms);
        println!("STONE_METRIC {details}");
    }

    fn import(&self, s: &mut Session) -> Value {
        let level = s.model.levels()[0].0;
        run(s, "import_cad", json!({"path": self.dxf, "position": "origin", "view": level}))
    }

    fn outlines(&self, s: &Session, imported: &Value) -> Vec<Vec<P2>> {
        assert_eq!(imported["scale"], 1.0, "fixture must be drawn in mm");
        let Some(Element::CadImport(instance)) = s.model.elements.get(id(imported)) else { panic!("missing CAD import") };
        let cad = &s.model.cads[&instance.cad];
        let raw = fs::read_to_string(&self.dxf).unwrap();
        let lines: Vec<_> = raw.lines().map(str::trim).collect();
        let expected = lines.as_chunks::<2>().0.iter().filter(|pair| **pair == ["0", "LWPOLYLINE"]).count();
        assert!(expected > 0, "fixture contains no outlines");
        let mut distinct = BTreeSet::new();
        let outlines: Vec<_> = cad
            .dxf()
            .entities
            .iter()
            .filter(|entity| cad.shows(entity, &instance.hidden))
            .map(|entity| {
                let Shape::Polyline { pts, closed: true } = &entity.shape else { panic!("fixture contains an open or unsupported entity") };
                assert!(
                    pts.len() >= 3 && crate::geom::ring_edges(pts).all(|(a, b)| a.dist(b) > 1.0),
                    "fixture has an edge at or below 1 mm"
                );
                let mut vertices: Vec<_> = pts.iter().map(|p| (p.0.to_bits(), p.1.to_bits())).collect();
                vertices.sort_unstable();
                assert!(distinct.insert(vertices), "fixture contains a duplicate stone outline");
                pts.clone()
            })
            .collect();
        assert_eq!(outlines.len(), expected, "some DXF outlines were dropped at import");
        assert_eq!(imported["entities"], expected);
        outlines
    }
}

fn elapsed(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

fn id(reply: &Value) -> Id {
    reply["id"].as_u64().unwrap()
}

fn records(m: &Model) -> BTreeSet<Id> {
    m.elements.iter().filter_map(|(&id, e)| matches!(e, Element::SurveyArea(_)).then_some(id)).collect()
}

fn same_points(a: &[P2], b: &[P2]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.dist(*b) < 1e-6)
}

fn check_mesh_coverage(fixture: &Fixture, m: &Model, source: Id) {
    eprintln!("STONE_CHECK {} mesh_coverage", fixture.case);
    let drawing = linework(m, source);
    assert!(drawing.fill.is_none());
    let (chart, developed) = drawing.developed(m).unwrap();
    let paths = developed.clipped_paths(&chart);
    assert_eq!(paths.len(), drawing.curves.len(), "face clipping lost or split outlines");
    for (path, curve) in paths.iter().zip(&developed.curves) {
        assert!(same_points(path, &curve.points()), "face clipping changed an interior outline");
    }

    // Independently render small batches that each fit the old aggregate stroke limit.
    // The full drawing must produce the same number of mesh triangles as all the batches.
    let mut batch = drawing.clone();
    let expected: usize = drawing
        .curves
        .chunks(128)
        .map(|curves| {
            batch.curves = curves.to_vec();
            let (_, triangles, incomplete) = render::face_linework::decal(m, &batch).expect("missing 3D decal for a batch of outlines");
            assert!(!incomplete, "a coverage batch hit its drawing budget");
            let edges: usize = curves.iter().map(|curve| curve.drawn_len() - 1).sum();
            assert!(triangles.len() >= 2 * edges && triangles.len() < 131_072, "invalid coverage batch");
            triangles.len()
        })
        .sum();

    // Both pen widths must reach the fast path, including wide mitres that cross the
    // border. Compare all lifted vertices, not only triangle counts.
    for style in ["Thin Lines", "Wide Lines"] {
        let mut styled = drawing.clone();
        styled.style = style.to_owned();
        let cached = render::face_linework::stroke_decals(m, m.guid(source), &styled).expect("survey missed the stroke cache");
        let original = render::face_linework::decal(m, &styled).unwrap();
        assert!(!cached.2 && !original.2);
        assert!(cached == original, "cached {style} changed the survey");
    }
    let scene = Scene::new(m);
    assert!(scene.incomplete_face_linework().is_empty(), "the full drawing hit its drawing budget");
    let mesh = Mesh::new(&scene, &Look::of_3d(m)).unwrap();
    let vertices = mesh.vertices[mesh.ink_from..mesh.clear_from]
        .iter()
        .filter(|v| mesh.owners.get((v.owner as usize).wrapping_sub(1)).is_some_and(|owner| owner.id == source))
        .count();
    assert_eq!(vertices, expected * 3, "3D mesh lost triangles from the drawing");
    println!("STONE_COVERAGE {}", json!({"case": fixture.case, "outlines": paths.len(), "triangles": expected}));
}

fn native(fixture: &Fixture, session: &mut Session, phase: &str, path: &Path, source: Id, expected: &BTreeSet<Id>) -> Session {
    let metric = format!("native_save_{phase}");
    let started = fixture.start(&metric);
    run(session, "save", json!({"path": path}));
    let ms = elapsed(started);
    let bytes = fs::metadata(path).unwrap().len();
    fixture.metric(&metric, ms, json!({"bytes": bytes, "records": expected.len()}));

    let metric = format!("native_reopen_{phase}");
    let mut reopened = Session::new();
    let started = fixture.start(&metric);
    let reply = run(&mut reopened, "open", json!({"path": path}));
    let ms = elapsed(started);
    assert!(reply["left_out"].is_null(), "open omitted fields: {}", reply["left_out"]);
    let a = linework(&reopened.model, source);
    let b = linework(&session.model, source);
    assert_eq!((a.host, a.face), (b.host, b.face));
    assert_eq!(a.curves.len(), b.curves.len());
    assert!(a.curves.iter().zip(&b.curves).all(|(a, b)| same_points(&a.points(), &b.points())), "open changed linework geometry");
    assert_eq!(&records(&reopened.model), expected);
    for &record in expected {
        let Some(Element::SurveyArea(a)) = reopened.model.elements.get(record) else { panic!("missing reopened record {record}") };
        let Some(Element::SurveyArea(b)) = session.model.elements.get(record) else { panic!("missing original record {record}") };
        assert_eq!((a.host, a.face, a.source_linework), (b.host, b.face, b.source_linework));
        assert_eq!(a.kind, b.kind);
        assert!(same_points(&a.outline, &b.outline) && a.holes.is_empty() && b.holes.is_empty(), "open changed record {record}");
    }
    fixture.metric(&metric, ms, json!({"bytes": bytes, "records": expected.len()}));
    reopened
}

#[test]
#[ignore = "release benchmark requiring DXF fixtures and an output directory"]
fn stone_workflow() {
    let fixture = Fixture::new();
    let mut s = Session::new();
    let mut wall = json!({"points": [[-200, 0], [fixture.width + 200, 0]], "height": 6400});
    if matches!(fixture.case.as_str(), "arc" | "arc_facade") {
        wall["arc"] = json!(30);
    }
    let host = run(&mut s, "wall", wall)["ids"][0].as_u64().unwrap();

    let started = fixture.start("dxf_import");
    let imported = fixture.import(&mut s);
    let ms = elapsed(started);
    let outlines = fixture.outlines(&s, &imported);
    let count = outlines.len();
    let points: usize = outlines.iter().map(Vec::len).sum();
    fixture.metric("dxf_import", ms, json!({"outlines": count, "points": points, "bytes": fs::metadata(&fixture.dxf).unwrap().len()}));

    let placement = json!({"host": host, "face": "exterior", "from_cad": id(&imported),
        "at": [fixture.width + 200, 200], "style": "Thin Lines"});
    let before = s.model.clone();
    let started = fixture.start("dxf_place");
    let placed = s.execute("face_linework", &placement);
    let ms = elapsed(started);
    let placed = match placed {
        Ok(placed) => placed,
        Err(reason) if reason.contains("curve points") || reason.contains("drawn points") => {
            assert_eq!(s.model, before, "refused placement changed the project");
            fixture.metric("dxf_place", ms, json!({"status": "refused", "reason": reason, "outlines": count, "points": points}));
            return;
        }
        Err(reason) => panic!("face_linework: {reason}"),
    };
    assert_eq!(placed["skipped"], 0);
    assert_eq!(placed["outside"], false);
    let source = id(&placed);
    let drawing = linework(&s.model, source).clone();
    assert_eq!(drawing.curves.len(), count);
    let placed_points: usize = drawing
        .curves
        .iter()
        .map(|curve| match curve {
            Curve::Poly { points, closed: true, .. } => points.len(),
            _ => panic!("placement changed a closed outline into another curve type"),
        })
        .sum();
    assert_eq!(placed_points, points);
    fixture.metric("dxf_place", ms, json!({"status": "ok", "outlines": count, "points": points}));

    let reopened = native(&fixture, &mut s, "drawing", &fixture.out.join("drawing.bimc"), source, &BTreeSet::new());
    check_mesh_coverage(&fixture, &reopened.model, source);
    drop(reopened);

    let record = json!({"from_linework": source, "item": "Stone"});
    let before = s.model.clone();
    let started = fixture.start("record_stones");
    let recorded = s.execute("survey_area", &record);
    let ms = elapsed(started);
    let recorded = match recorded {
        Ok(recorded) => recorded,
        Err(reason)
            if reason.contains("draw fewer")
                || reason.contains("Record fewer items")
                || reason.contains(&format!("more than {MAX_POINTS}")) =>
        {
            assert_eq!(s.model, before, "refused recording changed the project");
            fixture.metric("record_stones", ms, json!({"status": "refused", "reason": reason, "outlines": count}));
            return;
        }
        Err(reason) => panic!("survey_area: {reason}"),
    };
    let ids = recorded["ids"].as_array().unwrap();
    assert_eq!(ids.len(), count);
    let expected: BTreeSet<Id> = ids.iter().map(|id| id.as_u64().unwrap()).collect();
    assert_eq!(expected.len(), count);
    assert_eq!(records(&s.model), expected);
    assert_eq!(linework(&s.model, source), &drawing);
    fixture.metric("record_stones", ms, json!({"status": "ok", "records": count}));

    let started = fixture.start("undo");
    run(&mut s, "undo", json!({}));
    let ms = elapsed(started);
    assert!(records(&s.model).is_empty());
    assert_eq!(linework(&s.model, source), &drawing);
    fixture.metric("undo", ms, json!({"records": count}));

    let started = fixture.start("redo");
    run(&mut s, "redo", json!({}));
    let ms = elapsed(started);
    assert_eq!(records(&s.model), expected);
    assert_eq!(linework(&s.model, source), &drawing);
    fixture.metric("redo", ms, json!({"records": count}));

    native(&fixture, &mut s, "recorded", &fixture.out.join("recorded.bimc"), source, &expected);

    let started = fixture.start("stone_schedule_open");
    let schedule = run(&mut s, "schedule", json!({"template": "stone_schedule"}));
    let ms = elapsed(started);
    assert_eq!(schedule["rows"].as_array().unwrap().len(), count);
    fixture.metric("stone_schedule_open", ms, json!({"rows": count}));

    let sort = json!({"name": schedule["name"], "sort": [{"field": "Area", "descending": true}]});
    let started = fixture.start("stone_schedule_sort");
    let sorted = run(&mut s, "schedule", sort);
    let ms = elapsed(started);
    let area_column = sorted["columns"].as_array().unwrap().iter().position(|v| v == "Area (m²)").unwrap();
    let areas: Vec<_> = sorted["rows"].as_array().unwrap().iter().map(|row| row[area_column].as_f64().unwrap()).collect();
    assert_eq!(areas.len(), count);
    assert!(areas.windows(2).all(|pair| pair[0] >= pair[1]), "Stone Schedule is not sorted by descending area");
    fixture.metric("stone_schedule_sort", ms, json!({"rows": count, "field": "Area", "descending": true}));

    for (format, schema) in [("ifc4", "IFC4"), ("ifc4x3", "IFC4X3_ADD2"), ("ifc2x3", "IFC2X3")] {
        let path = fixture.out.join(format!("{format}.ifc"));
        let p = json!({"format": format, "path": path});
        let metric = format!("export_{format}");
        let started = fixture.start(&metric);
        let reply = run(&mut s, "export", p);
        let ms = elapsed(started);
        assert_eq!(reply["written"].as_array().unwrap().len(), 1);
        assert_eq!(reply["failed"], json!([]));
        assert_eq!(reply["warnings"][0]["category"], "facelinework");
        assert_eq!(reply["warnings"][0]["count"], 1);
        let text = fs::read_to_string(path).unwrap();
        assert!(text.contains(&format!("FILE_SCHEMA(('{schema}'))")));
        let exported = text.lines().filter(|line| line.contains("=IFCANNOTATION(") && line.contains(",'SurveyArea',")).count();
        assert_eq!(exported, count, "{schema} export omitted records");
        fixture.metric(&metric, ms, json!({"schema": schema, "bytes": text.len(), "records": exported, "warnings": reply["warnings"]}));
    }
}

#[test]
#[ignore = "release benchmark requiring DXF fixtures"]
fn stone_plan_cache() {
    let fixture = Fixture::new();
    let mut s = Session::new();
    let imported = fixture.import(&mut s);
    let count = fixture.outlines(&s, &imported).len();
    // The plan cache projects horizontal top-face linework. Place the same DXF on a floor.
    let floor =
        run(&mut s, "floor", json!({"boundary": [[-200, -200], [fixture.width + 200, -200], [fixture.width + 200, 6200], [-200, 6200]]}));
    let params = json!({"host": id(&floor), "face": "top", "from_cad": id(&imported), "at": [0, 0], "style": "Thin Lines"});
    let started = fixture.start("plan_floor_top_place");
    let placed = s.execute("face_linework", &params);
    let ms = elapsed(started);
    let placed = match placed {
        Ok(placed) => placed,
        Err(reason) if reason.contains("curve points") || reason.contains("drawn points") => {
            fixture.metric(
                "plan_floor_top_place",
                ms,
                json!({"status": "refused", "reason": reason, "outlines": count, "surface": "floor top"}),
            );
            return;
        }
        Err(reason) => panic!("face_linework: {reason}"),
    };
    let source = id(&placed);
    assert_eq!(placed["skipped"], 0);
    assert_eq!(placed["outside"], false);
    assert_eq!(linework(&s.model, source).curves.len(), count);
    let level = s.model.levels()[0].0;
    run(&mut s, "graphics", json!({"view": level, "hide_elements": [id(&imported)]}));
    let m = &s.model;
    let view = render::plan_fit(m, level, 1280, 800, false);
    let panned = View { cx: view.cx + 15.0, cy: view.cy + 15.0, ..view };
    let check = |drawing: &render::Drawing| {
        let outlines = drawing.owners.iter().filter(|&&id| id == Some(source)).count();
        assert_eq!(outlines, count, "plan drawing lost or split outlines");
    };
    for sample in 1..=5 {
        m.derived.plan_face_linework.clear();
        let started = fixture.start("plan_cache_cold");
        let cold = render::draw(m, level, view);
        let ms = elapsed(started);
        check(&cold);
        fixture.metric("plan_cache_cold", ms, json!({"sample": sample, "outlines": count, "surface": "floor top"}));

        let started = fixture.start("plan_cache_warm_pan");
        let warm = render::draw(m, level, panned);
        let ms = elapsed(started);
        check(&warm);
        fixture.metric("plan_cache_warm_pan", ms, json!({"sample": sample, "outlines": count, "surface": "floor top"}));
    }
}

#[test]
#[ignore = "release check using the noisy bay out of the survey generator"]
fn noisy_bay_keeps_every_stone_after_cleanup() {
    let fixture = Fixture::new();
    if fixture.case != "bay" {
        return;
    }
    let mut s = Session::new();
    let host = run(&mut s, "wall", json!({"points": [[0, 0], [4400, 0]], "height": 6400}))["ids"][0].as_u64().unwrap();
    let mut place = |file: &str, skipped: usize| {
        let path = fixture.dxf.with_file_name(file);
        let level = s.model.levels()[0].0;
        let import = run(&mut s, "import_cad", json!({"path":path, "position":"origin","view":level}));
        let result = run(
            &mut s,
            "face_linework",
            json!({"host":host, "face":"exterior","at":[4200,200],
            "style":"Thin Lines", "from_cad": id(&import)}),
        );
        assert_eq!(result["skipped"], skipped);
        assert_eq!(result["outside"], false);
        id(&result)
    };
    let clean = place("bay.dxf", 0);
    let noisy = place("bay-noisy.dxf", 4);
    let count = linework(&s.model, clean).curves.len();
    assert_eq!(linework(&s.model, clean).curves, linework(&s.model, noisy).curves);
    let recorded = run(&mut s, "survey_area", json!({"from_linework": noisy, "item":"Stone"}));
    assert_eq!(recorded["ids"].as_array().unwrap().len(), count);
    println!("STONE_NOISE {}", json!({"case":fixture.case,"skipped":4,"unchanged_outlines":count}));
}
