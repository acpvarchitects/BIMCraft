//! Schedules of survey areas (category `surveyarea`), for a restoration estimate: what each area measures on its host's face
//! (developed on a curved wall, on the slope of a roof, on a shaped wall's facets, less what openings take out), its
//! perimeter, its host, face, condition and survey; grouped and totalled by condition, survey and host; written as CSV and as
//! a workbook; and following its host changed, moved or deleted.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::model::{Element, Id};
use crate::survey_area::SurveyArea;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn first(v: &Value) -> Id {
    v["ids"].get(0).or(Some(&v["id"])).and_then(Value::as_u64).unwrap()
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() < tol
}

fn area_of(s: &Session, id: Id) -> &SurveyArea {
    match s.model.elements.get(id) {
        Some(Element::SurveyArea(a)) => a,
        other => panic!("{id} is no survey area: {other:?}"),
    }
}

/// A survey area on `face` of `host`, a rectangle in the face's `(u, v)`, of `condition`, found by `survey` (none if empty).
fn rect(s: &mut Session, host: Id, face: Value, [u0, v0, u1, v1]: [f64; 4], condition: &str, survey: &str) -> Id {
    let mut p = json!({"host": host, "face": face, "outline": [[u0, v0], [u1, v0], [u1, v1], [u0, v1]], "condition": condition});
    if !survey.is_empty() {
        p["survey"] = json!(survey);
    }
    first(&run(s, "survey_area", p))
}

/// The hosts and areas of the test model, by what they stand on.
struct Site {
    s: Session,
    wall: Id,
    arc: Id,
    floor: Id,
    roof: Id,
    on_wall: Id,
    on_arc: Id,
    on_floor: Id,
    on_roof: Id,
}

/// Two surveys, and an area on each of a straight wall, a curved wall, a floor with an opening and a hip roof, each worked
/// out by hand:
/// - the straight wall's exterior, 2 m by 1 m: 2 m², perimeter 6000 mm;
/// - the curved wall's interior (location line radius 2000, interior side radius 2100), 1000 mm along its line by 1000 mm
///   up: 1050 mm developed by 1000 mm, 1.05 m², perimeter 4100 mm;
/// - the floor's top, 3 m by 3 m over a 1 m square opening: 9 m² gross, 8 m² net, perimeter 12000 mm;
/// - the roof's south slope (30°), 2 m by 1 m in plan: 2 / cos 30° = 2.309401 m², perimeter 2 × 2000 + 2 × 1000 / cos 30°.
fn site() -> Site {
    let mut s = Session::new();
    run(&mut s, "survey", json!({"name": "Spring 2026", "date": "2026-04-15", "method": "visual"}));
    run(&mut s, "survey", json!({"name": "Autumn 2026", "date": "2026-10-02", "method": "scan"}));
    let wall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    let arc = first(&run(&mut s, "wall", json!({"points": [[0, 10000], [4000, 10000]], "arc": 180, "height": 3000})));
    let floor = first(&run(
        &mut s,
        "floor",
        json!({"boundary": [[0, 20000], [6000, 20000], [6000, 24000], [0, 24000]],
               "openings": [[[2000, 21000], [3000, 21000], [3000, 22000], [2000, 22000]]]}),
    ));
    let roof = first(&run(
        &mut s,
        "roof",
        json!({"boundary": [[0, 30000], [8000, 30000], [8000, 36000], [0, 36000]], "slope": 30, "overhang": 0}),
    ));
    let on_wall = rect(&mut s, wall, json!("exterior"), [1000.0, 500.0, 3000.0, 1500.0], "crust", "Spring 2026");
    let on_arc = rect(&mut s, arc, json!("interior"), [0.0, 1000.0, 1000.0, 2000.0], "efflorescence", "Spring 2026");
    let on_floor = rect(&mut s, floor, json!("top"), [1000.0, 20500.0, 4000.0, 23500.0], "crust", "Autumn 2026");
    let on_roof = rect(&mut s, roof, json!("top"), [3000.0, 30500.0, 5000.0, 31500.0], "biological-colonization", "Autumn 2026");
    Site { s, wall, arc, floor, roof, on_wall, on_arc, on_floor, on_roof }
}

fn cos30() -> f64 {
    30f64.to_radians().cos()
}

/// Each listed element's row, by its first id, as the reply gives them.
fn rows_by_id(r: &Value) -> Vec<(Id, Vec<Value>)> {
    let ids = r["elements"].as_array().unwrap();
    r["rows"].as_array().unwrap().iter().zip(ids).map(|(row, ids)| (ids[0].as_u64().unwrap(), row.as_array().unwrap().clone())).collect()
}

fn row_of(r: &Value, id: Id) -> Option<Vec<Value>> {
    rows_by_id(r).into_iter().find(|(i, _)| *i == id).map(|(_, row)| row)
}

const ESTIMATE: &str = "Restoration estimate";

/// The estimate's schedule: one row per area, its host, face, condition, survey, net area, what openings take, perimeter,
/// level and count, area and perimeter totalled.
fn estimate(s: &mut Session) -> Value {
    run(
        s,
        "schedule",
        json!({"name": ESTIMATE, "category": "surveyarea",
               "fields": ["Host", "Host Type", "Face", "Condition", "Survey", {"name": "Area", "total": true},
                          {"name": "Openings Area", "total": true}, {"name": "Perimeter", "total": true}, "Level",
                          {"name": "Count", "total": true}],
               "sort": ["Host", "Face"]}),
    )
}

#[test]
fn an_estimate_lists_each_area_measured_on_its_face_by_hand() {
    let Site { mut s, wall, arc, floor, roof, on_wall, on_arc, on_floor, on_roof } = site();
    let r = estimate(&mut s);
    assert_eq!(
        r["columns"],
        json!(["Host", "Host Type", "Face", "Condition", "Survey", "Area (m²)", "Openings Area (m²)", "Perimeter", "Level", "Count"])
    );
    let num = |v: &Value| v.as_f64().unwrap();
    let w = row_of(&r, on_wall).unwrap();
    assert_eq!((num(&w[0]), &w[2], &w[3], &w[4]), (wall as f64, &json!("exterior"), &json!("Crust"), &json!("Spring 2026")));
    assert!(near(num(&w[5]), 2.0, 1e-9) && near(num(&w[6]), 0.0, 1e-9) && near(num(&w[7]), 6000.0, 1e-6), "{w:?}");
    let a = row_of(&r, on_arc).unwrap();
    assert_eq!((num(&a[0]), &a[2], &a[3]), (arc as f64, &json!("interior"), &json!("Efflorescence")));
    assert!(near(num(&a[5]), 1.05, 1e-9) && near(num(&a[7]), 4100.0, 1e-6), "developed on the curve: {a:?}");
    let f = row_of(&r, on_floor).unwrap();
    assert_eq!((num(&f[0]), &f[2], &f[4]), (floor as f64, &json!("top"), &json!("Autumn 2026")));
    assert!(near(num(&f[5]), 8.0, 1e-9) && near(num(&f[6]), 1.0, 1e-9) && near(num(&f[7]), 12000.0, 1e-6), "{f:?}");
    let o = row_of(&r, on_roof).unwrap();
    assert_eq!((num(&o[0]), &o[3]), (roof as f64, &json!("Biological colonization")));
    let (roof_area, roof_perimeter) = (2.0 / cos30(), 4000.0 + 2000.0 / cos30());
    assert!(near(num(&o[5]), roof_area, 1e-6) && near(num(&o[7]), roof_perimeter, 1e-5), "on the slope: {o:?}");
    // Each its host's level (a roof stands on the level above), and its host's type.
    for (id, row) in rows_by_id(&r) {
        assert_eq!(row[8], if id == on_roof { "Level 2" } else { "Level 1" }, "{row:?}");
        assert!(row[1].as_str().is_some_and(|t| !t.is_empty()), "{row:?}");
    }
    // Totals under the rows: the areas, what openings took, the perimeters and the count.
    let t = r["totals"].as_array().unwrap();
    assert!(near(num(&t[5]), 2.0 + 1.05 + 8.0 + roof_area, 1e-6), "{t:?}");
    assert!(near(num(&t[6]), 1.0, 1e-9) && near(num(&t[9]), 4.0, 1e-9), "{t:?}");
    assert!(near(num(&t[7]), 6000.0 + 4100.0 + 12000.0 + roof_perimeter, 1e-5), "{t:?}");
    assert_eq!((t[0].clone(), t[3].clone()), (Value::Null, Value::Null));
}

#[test]
fn grouped_by_condition_survey_or_host_the_estimate_totals_each_group() {
    let Site { mut s, wall, on_wall, .. } = site();
    // A second area of crust on the straight wall, its interior this time: 1 m by 0.5 m.
    rect(&mut s, wall, json!("interior"), [4000.0, 0.0, 5000.0, 500.0], "crust", "Autumn 2026");
    let grouped = |s: &mut Session, by: &str| {
        run(
            s,
            "schedule",
            json!({"name": format!("By {by}"), "category": "surveyarea", "grouped": true, "sort": [by],
                   "fields": [by, {"name": "Area", "total": true}, {"name": "Perimeter", "total": true}, "Count"]}),
        )
    };
    let num = |v: &Value| v.as_f64().unwrap();
    let roof_area = 2.0 / cos30();
    let r = grouped(&mut s, "Condition");
    let rows: Vec<(String, f64, f64, f64)> = r["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (row[0].as_str().unwrap().to_string(), num(&row[1]), num(&row[2]), num(&row[3])))
        .collect();
    assert_eq!(rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["Biological colonization", "Crust", "Efflorescence"]);
    assert!(near(rows[0].1, roof_area, 1e-6) && rows[0].3 == 1.0, "{rows:?}");
    // Crust: the wall's two and the floor's.
    assert!(near(rows[1].1, 2.0 + 0.5 + 8.0, 1e-9) && near(rows[1].2, 6000.0 + 3000.0 + 12000.0, 1e-6) && rows[1].3 == 3.0, "{rows:?}");
    assert!(near(rows[2].1, 1.05, 1e-9) && rows[2].3 == 1.0, "{rows:?}");
    assert!(near(num(&r["totals"][1]), 2.0 + 0.5 + 8.0 + 1.05 + roof_area, 1e-6), "{}", r["totals"]);
    // By survey: spring has the wall's exterior and the curved wall, autumn the rest.
    let r = grouped(&mut s, "Survey");
    let rows = r["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{r}");
    assert_eq!((rows[0][0].clone(), rows[1][0].clone()), (json!("Autumn 2026"), json!("Spring 2026")));
    assert!(near(num(&rows[0][1]), 0.5 + 8.0 + roof_area, 1e-6) && num(&rows[0][3]) == 3.0, "{rows:?}");
    assert!(near(num(&rows[1][1]), 2.0 + 1.05, 1e-9) && num(&rows[1][3]) == 2.0, "{rows:?}");
    // By host: the straight wall's two areas come together, its row selects both.
    let r = grouped(&mut s, "Host");
    let row = row_of(&r, on_wall).unwrap();
    assert_eq!(row[0], json!(wall as f64));
    assert!(near(num(&row[1]), 2.5, 1e-9) && num(&row[3]) == 2.0, "{row:?}");
    let ids = r["elements"].as_array().unwrap().iter().find(|ids| ids[0] == json!(on_wall)).unwrap();
    assert_eq!(ids.as_array().unwrap().len(), 2);
}

/// The estimate as a spreadsheet sees it: its headings in metric, its rows, then its totals.
const CSV: &str = "\
Host,Host Type,Face,Condition,Survey,Area (m²),Openings Area (m²),Perimeter,Level,Count
100002.0,Generic - 200mm,exterior,Crust,Spring 2026,2.0,0.0,6000.0,Level 1,1.0
100003.0,Generic - 200mm,interior,Efflorescence,Spring 2026,1.05,0.0,4100.0,Level 1,1.0
100004.0,Generic - 200mm,top,Crust,Autumn 2026,8.0,1.0,12000.0,Level 1,1.0
100005.0,Generic - 300mm,top,Biological colonization,Autumn 2026,2.309401,0.0,6309.401077,Level 2,1.0
,,,,,13.359401,1.0,28409.401077,,4.0
";

#[test]
fn the_estimate_goes_to_csv_byte_for_byte_and_to_a_workbook_with_the_same_values() {
    let Site { mut s, .. } = site();
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("estimate.csv");
    let xlsx = dir.path().join("estimate.xlsx");
    estimate(&mut s);
    run(&mut s, "schedule", json!({"name": ESTIMATE, "path": csv.to_string_lossy()}));
    run(&mut s, "schedule", json!({"name": ESTIMATE, "path": xlsx.to_string_lossy()}));
    let text = std::fs::read_to_string(&csv).unwrap();
    assert_eq!(text, CSV, "\n{text}");
    // The workbook: one sheet, the same headings, and every cell the same value, numbers as numbers.
    let sheet = crate::xlsx::read(&std::fs::read(&xlsx).unwrap()).unwrap();
    let lines: Vec<Vec<&str>> = CSV.lines().map(|l| l.split(',').collect()).collect();
    assert_eq!(sheet.len(), lines.len(), "{sheet:?}");
    assert_eq!(sheet[0], lines[0], "headings");
    for (got, want) in sheet.iter().zip(&lines).skip(1) {
        for (g, w) in got.iter().zip(want.iter()) {
            match (g.parse::<f64>(), w.parse::<f64>()) {
                (Ok(a), Ok(b)) => assert!(near(a, b, 1e-9), "{got:?} against {want:?}"),
                _ => assert_eq!(g, w, "{got:?} against {want:?}"),
            }
        }
        // A spreadsheet's row may end at its last value; the rest are empty.
        assert!(want.iter().skip(got.len()).all(|w| w.is_empty()), "{got:?} against {want:?}");
    }
    let bytes = std::fs::read(&xlsx).unwrap();
    let sheet_xml = crate::xlsx::unzip(&bytes).into_iter().find(|(n, _)| n.starts_with("xl/worksheets/")).map(|(_, b)| b).unwrap();
    assert!(sheet_xml.contains("<v>2.309401</v>"), "an area is a number the spreadsheet sums: {sheet_xml}");
}

#[test]
fn a_shaped_wall_face_measures_on_its_facets_and_smoothed_on_its_surface() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000})));
    // One point in the middle of the exterior, 300 mm proud of it: four triangles from the corners to it.
    run(&mut s, "add_wall_face_point", json!({"id": w, "face": "exterior", "at": [2000, 1500], "z": 300}));
    let a = rect(&mut s, w, json!("exterior"), [0.0, 0.0, 4000.0, 3000.0], "soiling", "");
    let fields = json!(["Face", {"name": "Area", "total": true}, {"name": "Gross Area", "total": true}, "Perimeter"]);
    let r = run(&mut s, "schedule", json!({"name": "Shaped", "category": "surveyarea", "fields": fields}));
    let row = row_of(&r, a).unwrap();
    // By hand: the triangles over the 4 m edges are half |(4000, 0, 0) × (2000, 1500, 300)|, those over the 3 m edges half
    // |(0, 3000, 0) × (-2000, 1500, 300)|.
    let long = 0.5 * (1.2e6f64.powi(2) + 6e6f64.powi(2)).sqrt();
    let short = 0.5 * (9e5f64.powi(2) + 6e6f64.powi(2)).sqrt();
    let faceted = 2.0 * (long + short) / 1e6;
    let area = row[1].as_f64().unwrap();
    assert!(near(area, faceted, 1e-6), "{area} against {faceted} by hand");
    assert!(area > 12.0, "more than its flat 12 m²: {area}");
    // The outline runs along the face's edges, which stay flat: its perimeter is the rectangle's.
    assert!(near(row[3].as_f64().unwrap(), 14000.0, 1e-6), "{row:?}");
    // Smoothed, the face is a surface through the point: measured on it, as the 3D view draws it.
    run(&mut s, "edit_wall_face_shape", json!({"id": w, "face": "exterior", "smooth": true}));
    let r = run(&mut s, "schedule", json!({"name": "Shaped"}));
    let row = row_of(&r, a).unwrap();
    let smooth = row[1].as_f64().unwrap();
    let drawn: f64 = s
        .model
        .survey_decal(area_of(&s, a))
        .iter()
        .map(|[p, q, t]| {
            let n = crate::view3d::cross(crate::view3d::sub(*q, *p), crate::view3d::sub(*t, *p));
            0.5 * crate::view3d::dot(n, n).sqrt()
        })
        .sum::<f64>()
        / 1e6;
    assert!(near(smooth, drawn, 1e-4), "{smooth} against what the 3D view draws, {drawn}");
    assert!(smooth > 12.0 && (smooth - faceted).abs() > 1e-4, "{smooth}, faceted {faceted}");
    // With a window cut under it, the window comes out of its net area, not its gross.
    run(&mut s, "type", json!({"category": "window", "name": "Survey window", "width": 900, "height": 1200, "sill": 900}));
    run(&mut s, "window", json!({"wall": w, "offset": 3000, "type": "Survey window"}));
    let r = run(&mut s, "schedule", json!({"name": "Shaped"}));
    let row = row_of(&r, a).unwrap();
    let (net, gross) = (row[1].as_f64().unwrap(), row[2].as_f64().unwrap());
    assert!(near(gross, smooth, 1e-6) && net < gross - 1.0, "net {net}, gross {gross}");
}

#[test]
fn an_area_follows_its_host_changed_and_moved_in_the_schedule() {
    let Site { mut s, wall, roof, on_wall, on_roof, .. } = site();
    estimate(&mut s);
    let id = crate::schedule::named(&s.model, ESTIMATE).unwrap();
    let kept = |s: &Session| {
        let Some(Element::Schedule(sc)) = s.model.elements.get(id) else { panic!() };
        crate::schedule::table_kept(&s.model, Some(id), sc).unwrap()
    };
    let area_in = |s: &Session, who: Id| {
        let t = kept(s);
        let i = t.ids.iter().position(|ids| ids.contains(&who)).unwrap();
        (t.rows[i][5].as_f64().unwrap(), t.rows[i][7].as_f64().unwrap())
    };
    assert!(near(area_in(&s, on_roof).0, 2.0 / cos30(), 1e-6));
    // The roof steeper: the same plan, more on the slope.
    run(&mut s, "modify", json!({"id": roof, "slope": 45}));
    let cos45 = 45f64.to_radians().cos();
    let (a, p) = area_in(&s, on_roof);
    assert!(near(a, 2.0 / cos45, 1e-6) && near(p, 4000.0 + 2000.0 / cos45, 1e-5), "{a} {p}");
    // The wall moved: the area goes with it, measuring the same.
    run(&mut s, "move", json!({"ids": [wall], "by": [500, 2000]}));
    assert!(near(area_in(&s, on_wall).0, 2.0, 1e-9));
    // A window cut into the wall under it takes its share out.
    run(&mut s, "type", json!({"category": "window", "name": "Small", "width": 500, "height": 500, "sill": 750}));
    run(&mut s, "window", json!({"wall": wall, "offset": 2000, "type": "Small"}));
    let (a, _) = area_in(&s, on_wall);
    assert!(near(a, 2.0 - 0.25, 1e-9), "{a}");
    // The wall shortened under it (2500 mm long, the area's last 500 mm off it): what is left on the face, and the
    // conflict said.
    run(&mut s, "modify", json!({"id": wall, "end": [3000, 2000]}));
    let r = run(&mut s, "schedule", json!({"name": "Conflicts", "category": "surveyarea", "fields": ["Area", "Conflict"]}));
    let row = row_of(&r, on_wall).unwrap();
    assert!(near(row[0].as_f64().unwrap(), 1.5 - 0.25, 1e-9), "{row:?}");
    assert!(row[1].as_str().is_some_and(|c| c.contains("off its host's exterior face")), "{row:?}");
}

#[test]
fn a_deleted_host_or_area_leaves_the_schedule() {
    let Site { mut s, roof, on_arc, on_roof, on_wall, on_floor, .. } = site();
    assert_eq!(estimate(&mut s)["rows"].as_array().unwrap().len(), 4);
    run(&mut s, "delete", json!({"ids": [roof]}));
    let r = run(&mut s, "schedule", json!({"name": ESTIMATE}));
    assert!(row_of(&r, on_roof).is_none() && s.model.elements.get(on_roof).is_none(), "{r}");
    run(&mut s, "delete", json!({"ids": [on_arc]}));
    let r = run(&mut s, "schedule", json!({"name": ESTIMATE}));
    let left: Vec<Id> = rows_by_id(&r).into_iter().map(|(id, _)| id).collect();
    assert_eq!(left, [on_wall, on_floor]);
    assert!(near(r["totals"][5].as_f64().unwrap(), 10.0, 1e-9), "{}", r["totals"]);
    // Undone, both come back.
    run(&mut s, "undo", json!({}));
    run(&mut s, "undo", json!({}));
    assert_eq!(run(&mut s, "schedule", json!({"name": ESTIMATE}))["rows"].as_array().unwrap().len(), 4);
}

#[test]
fn a_mark_and_comments_are_project_parameters_of_survey_areas() {
    let Site { mut s, on_wall, on_floor, .. } = site();
    run(&mut s, "parameter", json!({"name": "Mark", "kind": "text", "categories": ["surveyarea"]}));
    run(&mut s, "parameter", json!({"name": "Comments", "kind": "text", "categories": ["surveyarea"]}));
    run(&mut s, "modify", json!({"id": on_wall, "params": {"Mark": "SA-01", "Comments": "Under the sill"}}));
    run(&mut s, "modify", json!({"id": on_floor, "params": {"Mark": "SA-02"}}));
    let r = run(
        &mut s,
        "schedule",
        json!({"name": "Marked", "category": "surveyarea", "fields": ["Mark", "Comments", "Area"], "filters": [{"field": "Mark", "op": "has-value"}]}),
    );
    assert_eq!(r["rows"], json!([["SA-01", "Under the sill", 2.0], ["SA-02", null, 8.0]]));
}

#[test]
fn the_stone_schedule_lists_stones_and_measures_them_live() {
    let mut s = Session::new();
    let wall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    run(&mut s, "survey", json!({"name": "Masonry survey", "date": "2026-04-15", "method": "visual"}));
    let mut item = |category: Option<&str>, start: f64, end: f64| {
        first(&run(
            &mut s,
            "survey_area",
            json!({"host": wall, "face": "exterior", "outline": [[start, 500], [end, 500], [end, 1500], [start, 1500]],
                   "item": category, "survey": "Masonry survey"}),
        ))
    };
    let stone = item(Some("Stone"), 1000.0, 3000.0);
    let lowercase_stone = item(Some("stone"), 3500.0, 4500.0);
    item(Some("Brick"), 4500.0, 5000.0);
    item(None, 5000.0, 6000.0);

    let schedule = run(&mut s, "schedule", json!({"template": "stone_schedule"}));
    let id = first(&schedule);
    assert!(matches!(s.model.elements.get(id), Some(Element::Schedule(_))));
    assert_eq!(schedule["name"], s.model.language.word("Stone Schedule"));
    assert_eq!(schedule["category"], "surveyarea");
    assert_eq!(schedule["rows"].as_array().unwrap().len(), 2);
    let column = |name| schedule["columns"].as_array().unwrap().iter().position(|v| v == name).unwrap();
    let area = column("Area (m²)");
    let count = column("Count");
    let row = row_of(&schedule, stone).unwrap();
    assert_eq!(row[column("Kind")], "Stone");
    assert_eq!(row[column("Survey")], "Masonry survey");
    assert_eq!(row[column("Host")].as_f64(), Some(wall as f64));
    assert_eq!(row[column("Face")], "exterior");
    assert_eq!(row[area].as_f64(), Some(2.0));
    assert_eq!(row_of(&schedule, lowercase_stone).unwrap()[area].as_f64(), Some(1.0));
    assert_eq!(schedule["totals"][area].as_f64(), Some(3.0));
    assert_eq!(schedule["totals"][count].as_f64(), Some(2.0));

    run(&mut s, "type", json!({"category": "window", "name": "Small", "width": 500, "height": 500, "sill": 750}));
    run(&mut s, "window", json!({"wall": wall, "offset": 2000, "type": "Small"}));
    let updated = run(&mut s, "schedule", json!({"name": schedule["name"]}));
    assert_eq!(first(&updated), id);
    assert_eq!(row_of(&updated, stone).unwrap()[area].as_f64(), Some(1.75));
    assert_eq!(updated["totals"][area].as_f64(), Some(2.75));
    assert_eq!(updated["totals"][count].as_f64(), Some(2.0));
}

#[test]
fn the_stone_schedule_reopens_after_a_name_collision_without_resetting_edits() {
    let mut s = Session::new();
    let base = s.model.language.word("Stone Schedule").to_string();
    let unrelated = run(&mut s, "schedule", json!({"name": base, "category": "surveyarea", "fields": ["Survey"]}));
    let request = json!({"template": "stone_schedule"});
    let stones = run(&mut s, "schedule", request.clone());
    let id = first(&stones);
    assert_eq!(stones["name"], format!("{base} 2"));
    assert_ne!(id, first(&unrelated));

    run(&mut s, "schedule", json!({"name": stones["name"], "fields": ["Kind", "Host"]}));
    let reopened = run(&mut s, "schedule", request);
    assert_eq!(first(&reopened), id);
    assert_eq!(reopened["columns"], json!(["Kind", "Host"]));
    assert_eq!(s.model.lookup().rare("schedule").count(), 2);

    assert!(s.execute("schedule", &json!({"template": "stone_schedule", "name": base})).is_err());
    assert_eq!(run(&mut s, "schedule", json!({"name": base})), unrelated);
    let named = run(&mut s, "schedule", json!({"template": "stone_schedule", "name": "North facade stones", "fields": ["Survey", "Area"]}));
    assert_eq!(named["name"], "North facade stones");
    assert_eq!(named["columns"], json!(["Survey", "Area (m²)"]));
}

#[test]
fn the_stone_schedule_reopens_after_the_project_language_changes() {
    let mut s = Session::new();
    run(&mut s, "language", json!({"code": "it"}));
    let request = json!({"template": "stone_schedule"});
    let made = run(&mut s, "schedule", request.clone());
    let id = first(&made);
    // The catalog entry can fall back to English. Seed the title a translated project would have saved.
    let title = s.model.language.translated("Stone Schedule").unwrap_or("Abaco delle pietre");
    if made["name"] != title {
        run(&mut s, "modify", json!({"id": id, "name": title}));
    }
    run(&mut s, "schedule", json!({"name": title, "fields": ["Kind", "Host"]}));
    run(&mut s, "language", json!({"code": "en"}));
    let history = s.history().len();

    let reopened = run(&mut s, "schedule", request);
    assert_eq!(first(&reopened), id);
    assert_eq!(reopened["name"], title);
    assert_eq!(reopened["columns"], json!(["Kind", "Host"]));
    assert_eq!(s.model.lookup().rare("schedule").count(), 1);
    assert_eq!(s.history().len(), history);
}

#[test]
fn the_stone_schedule_leaves_multiple_named_stone_schedules_separate() {
    let mut s = Session::new();
    let mut named = |name: &str, survey: &str| {
        run(
            &mut s,
            "schedule",
            json!({"template": "stone_schedule", "name": name, "filters": [{"field": "Survey", "op": "equals", "value": survey}]}),
        )
    };
    let north = named("North stones", "North elevation");
    let south = named("South stones", "South elevation");
    let preset = run(&mut s, "schedule", json!({"template": "stone_schedule"}));
    assert_eq!(preset["name"], "Stone Schedule");
    assert_eq!(s.model.lookup().rare("schedule").count(), 3);
    for saved in [north, south] {
        let reopened = run(&mut s, "schedule", json!({"template": "stone_schedule", "name": saved["name"]}));
        assert_eq!(reopened, saved);
    }
}

#[test]
fn crack_patterns_keeps_cracks_whose_face_is_gone_with_blank_length() {
    let mut s = Session::new();
    let host = first(&run(&mut s, "floor", json!({"boundary": [[0, 0], [4000, 0], [5000, 2000], [3000, 4000], [0, 3000]]})));
    let missing =
        first(&run(&mut s, "survey_area", json!({"host": host, "face": {"side": 4}, "outline": [[100, 50], [900, 50]], "crack": {}})));
    let kept = first(&run(&mut s, "survey_area", json!({"host": host, "face": "top", "outline": [[500, 300], [1500, 300]], "crack": {}})));
    let ordinary = first(&run(
        &mut s,
        "survey_area",
        json!({"host": host, "face": "top", "outline": [[500, 500], [800, 500], [800, 800]], "item": "Crack"}),
    ));
    // Save the starter before the edit so its established filter is exercised on both sides of the change.
    let starter = run(&mut s, "schedule", json!({"starter": "crack-patterns"}));
    let column = |table: &Value, name: &str| table["columns"].as_array().unwrap().iter().position(|v| v == name).unwrap();
    assert_eq!(row_of(&starter, missing).unwrap()[column(&starter, "Crack Length")].as_f64(), Some(800.0));
    run(&mut s, "modify", json!({"id": host, "boundary": [[0, 0], [4000, 0], [0, 3000]]}));
    let table = run(&mut s, "schedule", json!({"name": starter["name"]}));
    let row = row_of(&table, missing).unwrap_or_else(|| panic!("the still-recorded crack should be listed: {table}"));
    let length = column(&table, "Crack Length");
    let count = column(&table, "Count");
    assert!(row[length].is_null(), "without a face there is no measured length: {row:?}");
    assert_eq!(row[count].as_f64(), Some(1.0));
    assert!(row[column(&table, "Conflict")].as_str().is_some_and(|c| c.contains("no side 4 face")), "{row:?}");
    assert!(row_of(&table, kept).is_some());
    assert!(row_of(&table, ordinary).is_none());
    assert_eq!(table["totals"][length].as_f64(), Some(1000.0), "{table}");
    assert_eq!(table["totals"][count].as_f64(), Some(2.0), "{table}");

    let measured = run(
        &mut s,
        "schedule",
        json!({"name": "Measured cracks", "category": "surveyarea", "fields": ["Id", "Crack Length"],
               "filters": [{"field": "Crack Length", "op": "has-value"}]}),
    );
    assert_eq!(rows_by_id(&measured).into_iter().map(|(id, _)| id).collect::<Vec<_>>(), [kept]);
}

#[test]
fn crack_patterns_reports_when_recorded_length_extends_off_the_face() {
    let mut s = Session::new();
    let host = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    let crack =
        first(&run(&mut s, "survey_area", json!({"host": host, "face": "exterior", "outline": [[1000, 500], [5000, 500]], "crack": {}})));
    run(&mut s, "modify", json!({"id": host, "end": [1500, 0]}));
    let table = run(&mut s, "schedule", json!({"starter": "crack-patterns"}));
    let column = |name| table["columns"].as_array().unwrap().iter().position(|v| v == name).unwrap();
    let row = row_of(&table, crack).unwrap();
    let length = column("Crack Length");
    assert_eq!(row[length].as_f64(), Some(4000.0));
    assert_eq!(table["totals"][length].as_f64(), Some(4000.0));
    let conflict = column("Conflict");
    assert!(row[conflict].as_str().is_some_and(|c| c.contains("extends beyond its host face")), "{row:?}");
}
