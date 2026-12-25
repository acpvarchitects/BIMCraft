//! Decay quantities as reported by a survey colour fill and by the project schedule.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::model::Id;
use crate::render::{self, Prim, Rgb};

const PLAN: Id = 100000;

#[test]
fn crack_legend_tracks_open_strokes_and_counts_only_visible_cracks() {
    let mut s = Session::new();
    let floor = id(&run(&mut s, "floor", json!({"boundary":[[0,0],[6000,0],[6000,3000],[0,3000]]})));
    run(&mut s, "survey_area", json!({"host":floor,"face":"top","outline":square(4000,400),"condition":"crack"}));
    let mut cracks = Vec::new();
    for (x, width) in [(500, 0.25), (3000, 0.35)] {
        cracks.push(id(&run(
            &mut s,
            "survey_area",
            json!({
                "host":floor,"face":"top","outline":[[x,500],[x+300,500],[x+300,900]],
                "crack":{"width_mm":width,"direction":"stepped","evolution":"stable"}
            }),
        )));
    }
    let legend = run(&mut s, "colour_fill", json!({"view":PLAN,"by":"Crack Width","legend":true}));
    assert_eq!(legend["count"], 2, "{legend}");
    close(&legend["length_m"], 1.4);
    assert_ne!(legend["rows"][0]["color"], legend["rows"][1]["color"]);
    assert_eq!(legend["rows"][0]["value"], "0.25 mm");
    let drawing = render::plan(&s.model, PLAN, 900, 600);
    for (index, &owner) in cracks.iter().enumerate() {
        let [r, g, b] = serde_json::from_value::<[u8; 3]>(legend["rows"][index]["color"].clone()).unwrap();
        assert!(
            drawing
                .prims
                .iter()
                .zip(&drawing.owners)
                .any(|(p, id)| *id == Some(owner) && matches!(p, Prim::Fill {color, ..} if *color == Rgb(r,g,b)))
        );
        let Some(crate::model::Element::SurveyArea(area)) = s.model.elements.get(owner) else { panic!() };
        let triangles = s.model.survey_decal(area);
        assert!(!triangles.is_empty());
        // A closed triangle would paint the interior of the L.
        let painted: f64 =
            triangles.iter().map(|[a, b, c]| ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0).sum();
        assert!(painted > 0. && painted < 20000., "{painted}");
    }
    let detail = id(&run(&mut s, "detail_view", json!({"parent":PLAN,"region":[[0,0],[2000,2000]],"name":"Detail"})));
    let zoom = run(&mut s, "colour_fill", json!({"view":detail,"by":"Crack Direction","legend":true}));
    assert_eq!(zoom["count"], 1);
    close(&zoom["rows"][0]["length_m"], 0.7);
    let grouped = run(&mut s, "colour_fill", json!({"view":"{3D}","by":"Crack Evolution","legend":true}));
    assert_eq!(grouped["rows"][0]["count"], 2);
    close(&grouped["rows"][0]["length_m"], 1.4);
    run(&mut s, "section_box", json!({"view":"{3D}","on":true,"min":[0,0,-1000],"max":[2000,2000,1000]}));
    let clipped = run(&mut s, "colour_fill", json!({"view":"{3D}"}));
    assert_eq!(clipped["count"], 1);
    close(&clipped["length_m"], 0.7);
}

fn run(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn id(result: &Value) -> Id {
    result["id"].as_u64().or_else(|| result["ids"][0].as_u64()).unwrap()
}

fn square(x: i32, y: i32) -> [[i32; 2]; 4] {
    [[x, y], [x + 1000, y], [x + 1000, y + 1000], [x, y + 1000]]
}

fn close(got: &Value, want: f64) {
    let got = got.as_f64().unwrap_or_else(|| panic!("expected {want}, got {got}"));
    assert!((got - want).abs() < 1e-7, "expected {want}, got {got}");
}

fn volume(got: Option<&Value>, want: Option<f64>) {
    match want {
        Some(want) => close(got.expect("missing estimated volume"), want),
        None => assert_eq!(got, Some(&Value::Null)),
    }
}

fn totals(legend: &Value, count: u64, area: f64, estimated: Option<f64>) {
    assert_eq!(legend["count"], count, "{legend}");
    close(&legend["area_m2"], area);
    volume(legend.get("estimated_m3"), estimated);
}

fn group(legend: &Value, severity: Value, count: u64, area: f64, estimated: Option<f64>) {
    let rows = legend["rows"].as_array().unwrap();
    let row = rows.iter().find(|r| r["condition"] == "Crust" && r.get("severity") == Some(&severity)).unwrap_or_else(|| panic!("{legend}"));
    assert!(row["value"].is_string() && serde_json::from_value::<[u8; 3]>(row["color"].clone()).is_ok(), "{row}");
    totals(row, count, area, estimated);
}

fn matches_schedule(legend: &Value, schedule: &Value) {
    assert_eq!(schedule["columns"], json!(["Condition", "Severity", "Area (m²)", "Estimated Volume (m³)", "Count"]));
    let rows = schedule["rows"].as_array().unwrap();
    assert_eq!(legend["rows"].as_array().unwrap().len(), rows.len(), "{schedule}");
    for row in rows {
        group(legend, row[1].clone(), row[4].as_f64().unwrap() as u64, row[2].as_f64().unwrap(), row[3].as_f64());
        assert_eq!(row[0], "Crust");
    }
    let schedule_totals = &schedule["totals"];
    close(&schedule_totals[4], legend["count"].as_f64().unwrap());
    close(&schedule_totals[2], legend["area_m2"].as_f64().unwrap());
    volume(schedule_totals.get(3), legend["estimated_m3"].as_f64());
}

#[test]
fn decay_summary_legend_shares_live_quantities_with_the_schedule_and_follows_its_view() {
    let mut s = Session::new();
    let floor = id(&run(
        &mut s,
        "floor",
        json!({"boundary": [[0, 0], [6000, 0], [6000, 5000], [0, 5000]],
               "openings": [[[750, 750], [1250, 750], [1250, 1250], [750, 1250]]]}),
    ));
    run(&mut s, "create_parts", json!({"id": floor}));
    let [_, missing_depth, _] = [(500, Some(2), Some(8)), (1800, Some(2), None), (3500, None, Some(20))].map(|(x, severity, depth)| {
        id(&run(
            &mut s,
            "survey_area",
            json!({"host": floor, "face": "top", "outline": square(x, 500), "condition": "crust", "severity": severity, "depth": depth}),
        ))
    });
    let plain = id(&run(&mut s, "survey_area", json!({"host": floor, "face": "top", "outline": square(500, 3000)})));
    let unparted = id(&run(&mut s, "floor", json!({"boundary": [[7000, 0], [9500, 0], [9500, 3000], [7000, 3000]]})));
    let uncovered = id(&run(
        &mut s,
        "survey_area",
        json!({"host": unparted, "face": "top", "outline": square(7500, 500), "condition": "efflorescence", "depth": 10}),
    ));
    let plan = render::plan(&s.model, PLAN, 900, 600);
    assert!(plan.owners.contains(&Some(plain)) && plan.owners.contains(&Some(uncovered)));

    let legend = run(&mut s, "colour_fill", json!({"view": PLAN, "by": "Decay Summary (Parts)", "legend": true}));
    assert_eq!(legend["colour_fill"]["by"], "Decay Summary (Parts)");
    totals(&legend, 3, 2.75, None);
    group(&legend, json!(2), 2, 1.75, None);
    group(&legend, Value::Null, 1, 1.0, Some(0.020));
    let schedule = run(&mut s, "schedule", json!({"starter": "decay-summary"}));
    matches_schedule(&legend, &schedule);

    let detail = id(&run(&mut s, "detail_view", json!({"parent": PLAN, "region": [[0, 0], [3000, 2500]], "name": "Survey corner"})));
    let detail_legend = run(&mut s, "colour_fill", json!({"view": detail, "by": "Decay Summary (Parts)", "legend": true}));
    totals(&detail_legend, 2, 1.75, None);
    assert_eq!(detail_legend["rows"].as_array().unwrap().len(), 1);
    group(&detail_legend, json!(2), 2, 1.75, None);

    run(&mut s, "survey_area", json!({"id": missing_depth, "depth": 12}));
    let updated = run(&mut s, "colour_fill", json!({"view": PLAN}));
    totals(&updated, 3, 2.75, Some(0.038));
    group(&updated, json!(2), 2, 1.75, Some(0.018));
    let updated_schedule = run(&mut s, "schedule", json!({"starter": "decay-summary"}));
    matches_schedule(&updated, &updated_schedule);
    let detail_legend = run(&mut s, "colour_fill", json!({"view": detail}));
    totals(&detail_legend, 2, 1.75, Some(0.018));

    let drawing = render::plan(&s.model, detail, 900, 600);
    let boxes = render::legend_boxes(&s.model, detail, &drawing);
    assert_eq!(boxes.len(), 1);
    let [r, g, b] = serde_json::from_value::<[u8; 3]>(detail_legend["rows"][0]["color"].clone()).unwrap();
    assert!(drawing.prims.iter().zip(&drawing.owners).any(|(prim, owner)| {
        let Prim::Fill { rings, color } = prim else { return false };
        let legend = &boxes[0];
        owner.is_none()
            && *color == Rgb(r, g, b)
            && rings.iter().flatten().all(|&(x, y)| x >= legend.lo.0 && y >= legend.lo.1 && x <= legend.hi.0 && y <= legend.hi.1)
    }));

    let ordinary = run(&mut s, "colour_fill", json!({"view": PLAN, "by": "Condition", "legend": true}));
    assert_eq!(ordinary["count"], 5);
    assert!(ordinary.get("estimated_m3").is_none());
    assert!(ordinary["rows"].as_array().unwrap().iter().any(|r| r["value"].is_null() && r["count"] == 1));
}

#[test]
fn the_3d_decay_summary_follows_its_section_box() {
    let mut s = Session::new();
    let floor = id(&run(&mut s, "floor", json!({"boundary": [[0, 0], [6000, 0], [6000, 3000], [0, 3000]]})));
    run(&mut s, "create_parts", json!({"id": floor}));
    for (x, severity, depth) in [(500, 2, 8), (3500, 4, 12)] {
        run(
            &mut s,
            "survey_area",
            json!({"host": floor, "face": "top", "outline": square(x, 500), "condition": "crust", "severity": severity, "depth": depth}),
        );
    }

    run(&mut s, "section_box", json!({"view": "{3D}", "on": true, "min": [-100, -100, -1000], "max": [2000, 2000, 1000]}));
    let clipped = run(&mut s, "colour_fill", json!({"view": "{3D}", "by": "Decay Summary (Parts)", "legend": true}));
    totals(&clipped, 1, 1.0, Some(0.008));
    assert_eq!(clipped["rows"].as_array().unwrap().len(), 1);
    group(&clipped, json!(2), 1, 1.0, Some(0.008));

    let view = clipped["view"].as_u64().unwrap();
    let swatches = |s: &Session| {
        let drawing = render::legends_3d(&s.model, view, 900, 600).unwrap();
        drawing.prims.iter().filter(|prim| matches!(prim, Prim::Fill { color, .. } if *color != render::PAPER)).count()
    };
    assert_eq!(swatches(&s), 1);

    run(&mut s, "section_box", json!({"view": "{3D}", "on": false}));
    let restored = run(&mut s, "colour_fill", json!({"view": "{3D}"}));
    totals(&restored, 2, 2.0, Some(0.020));
    assert_eq!(restored["rows"].as_array().unwrap().len(), 2);
    group(&restored, json!(4), 1, 1.0, Some(0.012));
    assert_eq!(swatches(&s), 2);
}
