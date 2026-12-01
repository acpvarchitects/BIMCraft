//! A Family Type choice may turn on a nested cut of its actual host.

use super::*;

fn host_with_cutting_choice(cutter_x: i32, cells: i32) -> Value {
    // The same closed imported box with either 12 or 20,172 triangles.
    let extents = [820.0, 820.0, 82.0];
    let mut mesh = Vec::new();
    for axis in 0..3 {
        let u = (axis + 1) % 3;
        let v = (axis + 2) % 3;
        for high in [false, true] {
            let point = |i, j| {
                let mut p = [0.0; 3];
                p[axis] = if high { extents[axis] } else { 0.0 };
                p[u] = extents[u] * f64::from(i) / f64::from(cells);
                p[v] = extents[v] * f64::from(j) / f64::from(cells);
                p
            };
            for i in 0..cells {
                for j in 0..cells {
                    let a = point(i, j);
                    let b = point(i + 1, j);
                    let c = point(i + 1, j + 1);
                    let d = point(i, j + 1);
                    mesh.extend(if high { [[a, b, c], [a, c, d]] } else { [[a, c, b], [a, d, c]] });
                }
            }
        }
    }
    assert!(mesh.len() < crate::family::MAX_TRIANGLES);
    let cutter = json!({
        "category": "generic",
        "parameters": [{"name": "Enabled", "kind": "yesno", "value": false}, {"name": "Width", "value": 40}],
        "types": {"Plain": {}, "Cutting": {"Enabled": true}},
        "forms": [{"void": true, "cuts": "host", "visible": "Enabled",
            "profile": [[0, 0], ["Width", 0], ["Width", 40], [0, 40]], "from": -10, "to": 100}]
    });
    json!({
        "types": {"Standard": {}},
        "parameters": [
            {"name": "ToolType", "kind": "familytype", "of": "generic", "instance": true, "value": choice("Punch", "Plain")},
            {"name": "ToolX", "instance": true, "value": cutter_x}, {"name": "ToolWidth", "value": 40}
        ],
        "forms": [{"mesh": mesh}],
        "nested": [{"name": "Punch", "cut_host": true, "family": cutter}],
        "nested_instances": [{"family": "Punch", "type": "Plain", "label": "ToolType",
            "at": ["ToolX", 410], "params": {"Width": "ToolWidth"}}]
    })
}

#[test]
fn a_failed_host_cut_names_the_active_choice_and_preserves_the_component() {
    let mut s = Session::new();
    s.execute("family", &json!({"name": "Box", "definition": host_with_cutting_choice(1200, 41)}))
        .expect("the authored cutter is clear of the imported box");
    let id = run(&mut s, "component", json!({"family": "Box", "type": "Standard", "at": [0, 0], "params": {"ToolX": 410}}))["id"]
        .as_u64()
        .unwrap();
    let before = s.model.to_json().unwrap();
    let error = err(&mut s, "modify", json!({"id": id, "params": {"ToolType": choice("Punch", "Cutting")}}));
    assert!(s.model.to_json().unwrap() == before, "a failed cut must preserve the previous project state");
    assert!(error.contains("the form cut has 20172 triangles"), "the kernel must reject the overlapping cut: {error}");
    println!("Rejected component override: {error}");
    for detail in ["nested instance 1", "ToolType", "Punch", "Cutting", "20000"] {
        assert!(error.contains(detail), "the kernel refusal must identify the active choice: {error}");
    }
}

#[test]
fn enabling_a_host_cut_checks_the_bound_alternative_at_authoring_time() {
    let mut s = Session::new();
    let mut raw = host_with_cutting_choice(410, 41);
    raw["nested"][0]["cut_host"] = json!(false);
    s.execute("family", &json!({"name": "Box", "definition": raw})).expect("the imported box is valid with the switch off");
    let before = s.model.to_json().unwrap();
    let edit = json!({"name": "Box", "nest": {"name": "Punch", "cut_host": true}});
    let Err(error) = s.execute("family", &edit) else {
        panic!("enabling the cutter accepted the bound Cutting choice even though it overlaps the oversized target mesh");
    };
    assert!(s.model.to_json().unwrap() == before, "a refused edit must preserve the family");
    println!("Rejected family edit: {error}");
    for detail in ["ToolType", "Punch", "Cutting", "the form cut has 20172 triangles", "20000"] {
        assert!(error.contains(detail), "{error}");
    }
}

#[test]
fn a_disjoint_or_cuttable_box_accepts_the_cutting_choice() {
    for (offset, cells, removed) in [(1200, 41, 0.), (410, 1, 40. * 40. * 82.)] {
        let mut s = Session::new();
        crate::family::nested::take_validation_build_peak();
        s.execute("family", &json!({"name":"Box","definition":host_with_cutting_choice(offset, cells)})).unwrap();
        let builds = crate::family::nested::take_validation_build_peak();
        println!("Punch:Cutting control at X={offset}: {builds} nested builds in validation");
        let id = run(&mut s, "component", json!({"family":"Box","type":"Standard","at":[0,0]}))["id"].as_u64().unwrap();
        let volume = |m: &Model| {
            let Some(Element::Component(c)) = m.elements.get(id) else { panic!("expected component") };
            m.component_pieces(c).iter().map(|p| crate::ifc_geometry_tests::volume(&p.tris)).sum::<f64>()
        };
        let before = volume(&s.model);
        run(&mut s, "modify", json!({"id":id,"params":{"ToolType":choice("Punch","Cutting")}}));
        let after = volume(&s.model);
        println!("Punch:Cutting control at X={offset}, {} host triangles: {before:.2} -> {after:.2} mm3", 12 * cells * cells);
        assert!((before - 820. * 820. * 82.).abs() < 0.1);
        assert!((before - after - removed).abs() < 0.1);
    }
}

#[test]
fn a_label_alone_can_select_a_void_that_cuts_its_host() {
    let mut s = Session::new();
    let mut definition = host_with_cutting_choice(410, 41);
    definition["nested_instances"][0].as_object_mut().unwrap().remove("params");
    let Err(error) = s.execute("family", &json!({"name":"Box","definition":definition})) else {
        panic!("the Cutting choice must also be checked when the instance only has a label");
    };
    for detail in ["ToolType", "Punch", "Cutting", "20172", "20000"] {
        assert!(error.contains(detail), "{error}");
    }
}

#[test]
fn equivalent_host_types_share_the_actual_cut_trial() {
    fn builds(types: usize, cut_host: bool) -> usize {
        let mut definition = host_with_cutting_choice(410, 1);
        definition["types"] = Value::Object((0..types).map(|i| (format!("Box {i}"), json!({}))).collect());
        definition["nested"][0]["cut_host"] = json!(cut_host);
        let mut s = Session::new();
        crate::family::nested::take_validation_build_peak();
        run(&mut s, "family", json!({"name":"Box","definition":definition}));
        crate::family::nested::take_validation_build_peak()
    }
    let one = [builds(1, false), builds(1, true)];
    let many = [builds(128, false), builds(128, true)];
    println!("Actual host cut trials: 1 type {one:?} builds, 128 equivalent types {many:?} builds (off/on)");
    assert!(one[1] > one[0], "validation tried the active cutter on the host");
    assert_eq!(many[1] - many[0], one[1] - one[0], "equivalent host inputs run their cut trial once");
}

#[test]
fn a_label_only_checks_possible_cuts_when_the_catalog_gains_uncutting_types() {
    fn builds(types: usize) -> usize {
        let mut definition = host_with_cutting_choice(410, 1);
        definition["nested_instances"][0].as_object_mut().unwrap().remove("params");
        let mut spare = part("generic", "Spare", 5., 5., 5., false);
        spare["types"] = Value::Object((0..types).map(|i| (format!("Spare {i}"), json!({}))).collect());
        definition["nested"].as_array_mut().unwrap().push(json!({"name":"Spare","family":spare}));
        let mut s = Session::new();
        crate::family::nested::take_validation_build_peak();
        run(&mut s, "family", json!({"name":"Box","definition":definition}));
        crate::family::nested::take_validation_build_peak()
    }
    let one = builds(1);
    let many = builds(128);
    println!("Actual host cuts with a label alone: {one} builds with 1 uncutting type, {many} with 128");
    assert_eq!(one, many, "adding prevalidated alternatives that cannot cut adds no nested builds");
}
