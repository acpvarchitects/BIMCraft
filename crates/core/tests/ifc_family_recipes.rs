#![allow(clippy::unwrap_used)]
use bimcraft_core::{
    engine::Session,
    family::Piece,
    ifc, import,
    model::{Element, Model},
};
use serde_json::{Value, json};

fn placed(forms: Value) -> Model {
    let mut s = Session::new();
    s.execute("family", &json!({"name":"Fixture","definition":{"forms":forms,"types":{"A":{}}}})).unwrap();
    s.execute("component", &json!({"family":"Fixture","type":"A","at":[500,1000],"angle":30})).unwrap();
    (*s.model).clone()
}

fn bounds(m: &Model) -> ([f64; 3], [f64; 3]) {
    let c = m.elements.values().find_map(|e| if let Element::Component(c) = e { Some(c) } else { None }).unwrap();
    let points = m.component_pieces(c);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in points.iter().flat_map(|piece| piece.tris.iter().flatten()) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

fn reimport(file: &str) -> Model {
    let result = import::ifc(file.as_bytes(), "family.ifc").unwrap();
    assert!(result.skipped.is_empty(), "{:?}", result.skipped);
    result.model
}

fn volume(pieces: &[Piece]) -> f64 {
    pieces
        .iter()
        .flat_map(|p| &p.tris)
        .map(|[a, b, c]| a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0]))
        .sum::<f64>()
        .abs()
        / 6.
}

#[test]
fn a_circle_is_an_extrusion_and_an_arc_is_a_trimmed_circle_on_exchange() {
    let m = placed(json!([{"circle":{"centre":[0,0],"radius":40},"from":30,"to":90},
       {"sketch":[{"start":[0,0],"end":[30,0]},{"start":[30,0],"end":[30,80],"turn":180},
                  {"start":[30,80],"end":[0,80]},{"start":[0,80],"end":[0,0]}],"from":130,"to":180}]));
    let file = ifc::export(&m);
    assert_eq!(file.matches("=IFCEXTRUDEDAREASOLID(").count(), 2);
    assert_eq!(file.matches("=IFCTRIMMEDCURVE(").count(), 1);
    assert_eq!(file.matches("=IFCCIRCLE(").count(), 2);
    assert!(!file.contains("IFCTRIANGULATEDFACESET"));
    let (lo, hi) = bounds(&m);
    let (after_lo, after_hi) = bounds(&reimport(&file));
    for k in 0..3 {
        assert!((after_lo[k] - lo[k]).abs() < 1. && (after_hi[k] - hi[k]).abs() < 1.);
    }
}

#[test]
fn a_partial_revolve_keeps_its_start_angle_and_offset_axis() {
    let m = placed(json!([{"profile":[[30,0],[40,0],[40,55],[30,55]],"axis":[[20,-10],[20,15]],"from":35,"to":150}]));
    let file = ifc::export(&m);
    assert_eq!(file.matches("=IFCREVOLVEDAREASOLID(").count(), 2);
    let (lo, hi) = bounds(&m);
    let returned = reimport(&file);
    let (after_lo, after_hi) = bounds(&returned);
    let c = returned.elements.values().find_map(|e| if let Element::Component(c) = e { Some(c) } else { None }).unwrap();
    let (sin, cos) = 92.5_f64.to_radians().sin_cos();
    let (yaw_s, yaw_c) = 30_f64.to_radians().sin_cos();
    for piece in returned.component_pieces(c) {
        for tri in piece.tris {
            assert!(
                !tri.iter().all(|p| {
                    let x = yaw_c * (p[0] - 500.) + yaw_s * (p[1] - 1000.);
                    ((x - 20.) * sin + p[2] * cos).abs() < 0.01
                }),
                "unexpected cap inside the revolve at 92.5 degrees: {tri:?}"
            );
        }
    }
    for k in 0..3 {
        assert!((after_lo[k] - lo[k]).abs() < 1. && (after_hi[k] - hi[k]).abs() < 1., "{lo:?} {hi:?}: {after_lo:?} {after_hi:?}");
    }
}

#[test]
fn a_cut_is_exchanged_as_a_difference_and_the_reader_keeps_its_volume() {
    let m = placed(json!([{"profile":[[0,0],[200,0],[200,250],[0,250]],"to":100},
        {"profile":[[50,50],[125,50],[125,150],[50,150]],"from":-10,"to":110,"void":true}]));
    let file = ifc::export(&m);
    assert!(file.contains("IFCBOOLEANRESULT(.DIFFERENCE."));
    let returned = reimport(&file);
    let c = returned.elements.values().find_map(|e| if let Element::Component(c) = e { Some(c) } else { None }).unwrap();
    assert!((volume(&returned.component_local_pieces(c)) - 4_250_000.).abs() < 1.);
}

#[test]
fn full_revolutions_have_one_sweep_and_older_schema_keeps_its_mesh() {
    let m = placed(json!([{"profile":[[30,0],[40,0],[40,50],[30,50]],"axis":[[0,0],[0,1]],"from":20,"to":380}]));
    let ifc4 = ifc::export(&m);
    assert_eq!(ifc4.matches("=IFCREVOLVEDAREASOLID(").count(), 1);
    assert!(!ifc4.contains("IFCBOOLEANRESULT"));
    let older = ifc::export_as(&m, ifc::Origin::Internal, ifc::Schema::Ifc2x3);
    assert!(older.contains("IFCFACETEDBREP"));
    assert!(!older.contains("IFCREVOLVEDAREASOLID"));
}

#[test]
fn a_cut_affects_only_the_solids_before_it_and_each_solid_keeps_its_material() {
    let m = placed(json!([{"profile":[[0,0],[100,0],[100,100],[0,100]],"to":100,"material":"Concrete"},
        {"profile":[[10,10],[20,10],[20,20],[10,20]],"from":-1,"to":101,"void":true},
        {"profile":[[10,10],[20,10],[20,20],[10,20]],"from":10,"to":20,"material":"Timber"}]));
    let step = ifc::export(&m);
    assert_eq!(step.matches("IFCBOOLEANRESULT(.DIFFERENCE.").count(), 1);
    assert_eq!(step.matches("=IFCCSGSOLID(").count(), 1);
    assert!(step.contains("'SolidModel'"));
    let imported = reimport(&step);
    let c = imported.elements.values().find_map(|e| if let Element::Component(c) = e { Some(c) } else { None }).unwrap();
    let pieces = imported.component_local_pieces(c);
    assert!((volume(&pieces) - 991_000.).abs() < 1.);
    assert_eq!(pieces.iter().filter(|p| !p.material.is_empty()).count(), 2);
}

#[test]
fn explicit_cut_join_and_uncut_keep_the_evaluated_mesh_and_occupied_volume() {
    const SLAB: &str = "11400000-0000-4000-8000-000000000001";
    const TOOL: &str = "11400000-0000-4000-8000-000000000002";
    let slab = json!({"guid": SLAB, "profile": [[0,0],[100,0],[100,100],[0,100]], "to": 100});
    let mut tool = json!({"guid": TOOL, "profile": [[10,10],[30,10],[30,30],[10,30]], "from": -10, "to": 110, "void": true});
    let mut earlier = slab.clone();
    earlier["cut_by"] = json!([TOOL]);
    let mut excluded = slab.clone();
    excluded["uncut_by"] = json!([TOOL]);
    let mut joined = slab;
    joined["joined_by"] = json!([TOOL]);
    let explicit_void = json!([tool.clone(), earlier]);
    let excluded_void = json!([excluded, tool.clone()]);
    tool["void"] = json!(false);
    for (forms, expected) in [(explicit_void, 960_000.), (excluded_void, 1_000_000.), (json!([joined, tool]), 1_008_000.)] {
        let file = ifc::export(&placed(forms));
        assert!(file.contains("IFCTRIANGULATEDFACESET"));
        assert!(!file.contains("IFCEXTRUDEDAREASOLID"));
        let model = reimport(&file);
        let c = model.elements.values().find_map(|e| if let Element::Component(c) = e { Some(c) } else { None }).unwrap();
        assert!((volume(&model.component_local_pieces(c)) - expected).abs() < 1.);
    }
}

#[test]
fn painting_a_family_or_one_placed_face_keeps_its_facet_representation() {
    const FORM: &str = "11400000-0000-4000-8000-000000000003";
    let mut solid = json!({"guid": FORM, "profile":[[0,0],[100,0],[100,100],[0,100]], "to":40, "material":"Concrete"});
    let mut s = Session::new();
    s.execute("material", &json!({"name":"Steel","color":[105,115,125]})).unwrap();
    s.execute("family", &json!({"name":"Block","types":{"A":{}},"forms":[solid.clone()]})).unwrap();
    let id = s.execute("component", &json!({"family":"Block","type":"A","at":[0,0]})).unwrap()["id"].as_u64().unwrap();
    let plain = ifc::export(&s.model);
    assert!(plain.contains("=IFCEXTRUDEDAREASOLID("));
    s.execute("paint", &json!({"id": id, "form": FORM, "face":"end","material":"Timber"})).unwrap();
    for schema in [ifc::Schema::Ifc4, ifc::Schema::Ifc4x3, ifc::Schema::Ifc2x3] {
        let file = ifc::export_as(&s.model, ifc::Origin::Internal, schema);
        check_painted_box(&file, "Timber", "Concrete");
    }
    solid["paint"] = json!([{"face":"end","material":"Timber"}]);
    let family_painted = ifc::export(&placed(json!([solid])));
    check_painted_box(&family_painted, "Timber", "Concrete");
    s.execute("paint", &json!({"id": id,"face":"all","material":"Steel"})).unwrap();
    s.execute("paint", &json!({"id": id,"form":FORM,"face":"end","material":"Glass"})).unwrap();
    let file = ifc::export(&s.model);
    let imported = check_painted_box(&file, "Glass", "Steel");
    assert_eq!(imported.materials["Glass"].transparency, s.model.materials["Glass"].transparency);
}

fn check_painted_box(file: &str, cap: &str, sides: &str) -> Model {
    use std::collections::BTreeSet;
    assert_eq!(file.matches("=IFCFACETEDBREP(").count(), 1);
    assert!(!file.contains("IFCEXTRUDEDAREASOLID"));
    let face_ids: BTreeSet<_> = file.lines().filter_map(|l| l.split_once("=IFCFACE(").map(|(id, _)| id)).collect();
    assert_eq!(face_ids.len(), 12);
    let styled: BTreeSet<_> =
        file.lines().filter_map(|l| l.split_once("=IFCSTYLEDITEM(")?.1.split(',').next()).filter(|id| face_ids.contains(id)).collect();
    assert_eq!(styled, face_ids, "each triangle has its own surface style");
    let model = reimport(file);
    let c = model.elements.values().find_map(|e| if let Element::Component(c) = e { Some(c) } else { None }).unwrap();
    let pieces = model.component_local_pieces(c);
    assert!((volume(&pieces) - 400_000.).abs() < 1.);
    let top = pieces.iter().find(|p| p.material == cap).unwrap();
    assert_eq!(top.tris.len(), 2);
    assert!(top.tris.iter().flatten().all(|p| (p[2] - 40.).abs() < 1e-6));
    assert_eq!(pieces.iter().find(|p| p.material == sides).unwrap().tris.len(), 10);
    model
}
