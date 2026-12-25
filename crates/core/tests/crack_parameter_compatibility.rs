#![allow(clippy::unwrap_used)]

use bimcraft_core::engine::Session;
use bimcraft_core::geom::P2;
use bimcraft_core::graphics::colour_fill::{ColourFill, coloured};
use bimcraft_core::graphics::{ViewFilter, ViewTemplate, graphics_mut, graphics_of};
use bimcraft_core::library::Kind;
use bimcraft_core::model::{Element, Id, Schedule};
use bimcraft_core::schedule::{Field, Filter, Op, Sort, table};
use serde_json::{Value, json};

const CATEGORY: &str = "surveyarea";
const CLASHES: [&str; 5] = ["Crack Width", "Crack Direction", "Crack Evolution", "Observed On", "Crack Length"];

fn run(session: &mut Session, command: &str, params: Value) -> Value {
    session.execute(command, &params).map_err(|error| format!("{command} {params}: {error}")).unwrap()
}

#[test]
fn legacy_crack_parameters_keep_values_schedules_and_colour_maps_when_opened() {
    let mut session = Session::new();
    let wall = run(&mut session, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000}))["ids"][0].as_u64().unwrap();
    let area = run(
        &mut session,
        "survey_area",
        json!({"host": wall, "face": "exterior", "outline": [[100, 100], [400, 100], [400, 500]], "item": "Recorded crack"}),
    )["id"]
        .as_u64()
        .unwrap();
    let values = [json!(0.35), json!("stepped"), json!("stable"), json!("2026-04-15"), json!(500.0)];
    let stand_ins = CLASHES.map(|name| format!("Survey {name}"));
    let mut identities = Vec::new();
    for (index, name) in stand_ins.iter().enumerate() {
        let categories = if index == 0 { json!([CATEGORY, "wall"]) } else { json!([CATEGORY]) };
        let kind = if values[index].is_number() { "number" } else { "text" };
        run(&mut session, "parameter", json!({"name": name, "categories": categories, "kind": kind, "description": "On-site record"}));
        identities
            .push((session.model.library.id(&Kind::Parameter, name).unwrap(), session.model.library.guid(&Kind::Parameter, name).unwrap()));
    }
    run(&mut session, "parameter", json!({"name": "Crack Width Legacy", "kind": "number", "categories": [CATEGORY]}));
    let params: serde_json::Map<String, Value> = stand_ins.iter().cloned().zip(values.iter().cloned()).collect();
    run(&mut session, "modify", json!({"id": area, "params": params}));
    run(&mut session, "modify", json!({"id": area, "params": {"Crack Width Legacy": 9}}));
    run(&mut session, "modify", json!({"id": wall, "params": {"Survey Crack Width": 2}}));

    let mut fields: Vec<Field> = stand_ins.iter().cloned().map(|name| Field { name, ..Field::default() }).collect();
    fields[0].heading = Some("Width measured on site".into());
    fields.push(Field { name: "Doubled Width".into(), formula: Some("Survey Crack Width * 2".into()), ..Field::default() });
    let rule = Filter { field: stand_ins[1].clone(), op: Op::Equals, value: values[1].clone() };
    let fill = ColourFill { by: stand_ins[1].clone(), colors: [("stepped".into(), [21, 84, 150])].into(), legend: Some(P2(10.0, 20.0)) };
    let level: Id = 100000;
    let model = session.model_mut();
    let schedule_id = model.insert(Element::Schedule(Schedule {
        name: "Field measurements".into(),
        of: CATEGORY.into(),
        fields,
        filters: vec![rule.clone()],
        sort: vec![Sort { field: stand_ins[0].clone(), descending: true }],
        ..Schedule::default()
    }));
    model.view_filters.insert("Stepped observations".into(), ViewFilter { categories: vec![CATEGORY.into()], rules: vec![rule] });
    let mut template = ViewTemplate::default();
    template.graphics.colour_fills.insert(CATEGORY.into(), fill.clone());
    model.view_templates.insert("Survey map".into(), template);
    graphics_mut(model.elements.get_mut(level).unwrap()).unwrap().colour_fills.insert(CATEGORY.into(), fill.clone());
    model.sync_library();
    model.check().unwrap();
    let mut legacy = model.to_json().unwrap();
    // Simulate names a saved format-10001 file could use before these became built-in fields.
    // The writer uses the parameter GUID for most references, but the formulas and colour fill use names.
    for (from, to) in stand_ins.iter().zip(CLASHES) {
        legacy = legacy.replace(from, to);
    }
    assert_eq!(serde_json::from_str::<Value>(&legacy).unwrap()["format"], 10001);

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("field-report.bimcraft");
    std::fs::write(&path, legacy).unwrap();
    let mut opened = Session::new();
    let reply = run(&mut opened, "open", json!({"path": path}));
    assert!(reply["left_out"].as_array().is_none_or(Vec::is_empty), "{reply}");
    let model = &opened.model;
    let renamed: Vec<_> = identities
        .into_iter()
        .zip(CLASHES)
        .map(|((id, guid), original)| {
            let item = model.library.get(id).unwrap();
            assert_eq!(item.guid, guid);
            assert_ne!(item.name, original);
            assert_eq!(reply["renamed"][original], item.name);
            assert_eq!(model.parameters[&item.name].description, "On-site record");
            assert!(!model.parameters.contains_key(original));
            item.name.as_str()
        })
        .collect();
    let params = model.elements.get(area).unwrap().params().unwrap();
    for (name, value) in renamed.iter().zip(&values) {
        assert_eq!(&params[*name], value);
    }
    assert_eq!(params["Crack Width Legacy"], json!(9));
    assert_eq!(model.elements.get(wall).unwrap().params().unwrap()[renamed[0]], json!(2));
    let Some(Element::Schedule(schedule)) = model.elements.get(schedule_id) else { panic!("missing schedule") };
    assert_eq!(schedule.fields[0].heading.as_deref(), Some("Width measured on site"));
    assert_eq!(schedule.filters[0].field, renamed[1]);
    assert_eq!(schedule.sort[0].field, renamed[0]);
    let expected_row: Vec<_> = values.into_iter().chain([json!(0.7)]).collect();
    assert_eq!(table(model, schedule).unwrap().rows, vec![expected_row]);
    assert_eq!(model.view_filters["Stepped observations"].matching(model), std::collections::BTreeSet::from([area]));
    for scheme in
        [&graphics_of(model, level).unwrap().colour_fills[CATEGORY], &model.view_templates["Survey map"].graphics.colour_fills[CATEGORY]]
    {
        assert_eq!(scheme.by, renamed[1]);
        assert_eq!(scheme.colors, fill.colors);
        assert_eq!(scheme.legend, fill.legend);
        assert_eq!(coloured(model, CATEGORY, scheme)[&area], (Some("stepped".into()), [21, 84, 150]));
    }

    let path = directory.path().join("field-report-after.bimc");
    run(&mut opened, "save", json!({"path": path}));
    let mut reopened = Session::new();
    run(&mut reopened, "open", json!({"path": path}));
    assert_eq!(reopened.model, opened.model);
}

#[test]
fn legacy_crack_parameter_compatibility_keeps_new_commands_strict() {
    let mut session = Session::new();
    for name in CLASHES {
        let error = session.execute("parameter", &json!({"name": name, "categories": [CATEGORY]})).unwrap_err();
        assert!(error.contains("of their own"), "{error}");
    }
    let wall = run(&mut session, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000}))["ids"][0].as_u64().unwrap();
    run(
        &mut session,
        "survey_area",
        json!({"host": wall, "face": "exterior", "outline": [[100, 100], [400, 100]], "crack": {"width_mm": 0.25}}),
    );
    run(&mut session, "schedule", json!({"starter": "crack-patterns"}));
    run(&mut session, "colour_fill", json!({"view": "{3D}", "by": "Crack Width"}));
    let (read, left_out) = bimcraft_core::model::Model::read(&session.model.to_json().unwrap()).unwrap();
    assert_eq!(read, *session.model);
    assert!(left_out.is_empty());
}

#[test]
fn legacy_crack_calculated_fields_keep_headings_and_schedule_references() {
    let mut session = Session::new();
    let wall = run(&mut session, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000}))["ids"][0].as_u64().unwrap();
    for (x, width) in [(100, 100), (500, 200), (1000, 300)] {
        run(
            &mut session,
            "survey_area",
            json!({"host": wall, "face": "exterior", "outline": [[x, 500], [x + width, 500], [x + width, 600], [x, 600]],
                   "item": "Recorded crack"}),
        );
    }
    run(&mut session, "parameter", json!({"name": "Crack Length Legacy", "kind": "length", "categories": [CATEGORY]}));

    let old = ["Crack Length", "Crack Width", "Crack Direction", "Crack Evolution", "Observed On"];
    let names = old.map(|name| format!("Survey {name}"));
    let formulas =
        ["Perimeter / 2", "Survey Crack Length / 4", "Survey Crack Width + 1", "Survey Crack Direction + 2", "Survey Crack Evolution + 3"];
    let mut fields: Vec<Field> = names
        .iter()
        .cloned()
        .zip(formulas)
        .map(|(name, formula)| Field { name, formula: Some(formula.into()), ..Field::default() })
        .collect();
    fields[0].kind = Some(bimcraft_core::schedule::Kind::Length);
    fields[2].heading = Some("Direction score".into());
    fields.push(Field {
        name: "Control".into(),
        formula: Some("Survey Observed On + Survey Crack Length + Crack Length Legacy 2".into()),
        ..Field::default()
    });
    fields.push(Field { name: "Crack Length Legacy 2".into(), formula: Some("Count".into()), ..Field::default() });
    let model = session.model_mut();
    let first = model.insert(Element::Schedule(Schedule {
        name: "Lesioni".into(),
        of: CATEGORY.into(),
        fields,
        filters: vec![Filter { field: names[0].clone(), op: Op::Greater, value: json!(250) }],
        sort: vec![Sort { field: names[1].clone(), descending: true }],
        ..Schedule::default()
    }));
    let second = model.insert(Element::Schedule(Schedule {
        name: "Doppio abaco".into(),
        of: CATEGORY.into(),
        fields: vec![Field { name: names[0].clone(), formula: Some("Perimeter".into()), ..Field::default() }],
        ..Schedule::default()
    }));
    let walls = model.insert(Element::Schedule(Schedule {
        name: "Abaco muri".into(),
        of: "wall".into(),
        fields: vec![Field { name: names[0].clone(), formula: Some("Length / 2".into()), ..Field::default() }],
        ..Schedule::default()
    }));
    model.sync_library();
    model.check().unwrap();
    let mut legacy = model.to_json().unwrap();
    for (from, to) in names.iter().zip(old) {
        legacy = legacy.replace(from, to);
    }
    assert_eq!(serde_json::from_str::<Value>(&legacy).unwrap()["format"], 10001);

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("calculated-fields.bimcraft");
    std::fs::write(&path, legacy).unwrap();
    let mut opened = Session::new();
    let reply = run(&mut opened, "open", json!({"path": path}));
    let model = &opened.model;
    let schedule = |id| {
        let Some(Element::Schedule(sc)) = model.elements.get(id) else { panic!("missing schedule {id}") };
        sc
    };
    let sc = schedule(first);
    for (index, before) in old.into_iter().enumerate() {
        let field = &sc.fields[index];
        assert_ne!(field.name, before);
        assert_eq!(field.heading.as_deref(), Some(if index == 2 { "Direction score" } else { before }));
        assert_eq!(reply["renamed"][format!("schedule {first}: {before}")], field.name);
    }
    assert_eq!(sc.fields[0].formula.as_deref(), Some("Perimeter / 2"));
    assert_eq!(sc.fields[6].name, "Crack Length Legacy 2");
    assert_eq!(sc.filters[0].field, sc.fields[0].name);
    assert_eq!(sc.sort[0].field, sc.fields[1].name);
    assert_eq!(
        table(model, sc).unwrap().rows,
        vec![
            vec![json!(400.0), json!(100.0), json!(101.0), json!(103.0), json!(106.0), json!(507.0), json!(1.0)],
            vec![json!(300.0), json!(75.0), json!(76.0), json!(78.0), json!(81.0), json!(382.0), json!(1.0)],
        ],
    );
    let other = &schedule(second).fields[0];
    assert_eq!(other.heading.as_deref(), Some("Crack Length"));
    assert_ne!(other.name, sc.fields[0].name);
    assert_eq!(reply["renamed"][format!("schedule {second}: Crack Length")], other.name);
    assert_eq!(reply["renamed"].as_object().unwrap().len(), 6);
    assert_eq!(schedule(walls).fields[0].name, "Crack Length");
    assert!(model.parameters.contains_key("Crack Length Legacy"));

    let path = directory.path().join("calculated-fields-reopened.bimc");
    run(&mut opened, "save", json!({"path": path}));
    let mut reopened = Session::new();
    let reply = run(&mut reopened, "open", json!({"path": path}));
    assert!(reply.get("renamed").is_none(), "{reply}");
    assert_eq!(reopened.model, opened.model);
}
