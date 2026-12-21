use super::{fails, near, run, session, wall, wall_of};
use crate::ifc::{Origin, Schema};
use crate::model::{Element, Model};
use crate::walls::shape::{FaceShape, WallShape};
use serde_json::{Value, json};

fn exterior(s: &mut crate::engine::Session, id: u64) -> Value {
    run(s, "edit_wall_face_shape", json!({"id": id, "face": "exterior"}))
}

#[test]
fn smoothing_toggles_in_place_and_survives_incremental_and_replacement_edits() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let set = |smooth: bool| json!({"id": id, "face": "exterior", "smooth": smooth});
    assert_eq!(exterior(&mut s, id)["smooth"], false);
    fails(&mut s, "edit_wall_face_shape", set(true));
    fails(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "exterior", "smooth": "true"}));
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": "exterior", "at": [1200, 1400], "z": 80}));
    run(&mut s, "add_wall_face_split_line", json!({"id": id, "face": "exterior", "a": [0, 0], "b": [1200, 1400]}));
    let faceted = exterior(&mut s, id);
    assert_eq!(faceted["smooth"], false);
    run(&mut s, "edit_wall_face_shape", set(true));
    let smoothed = exterior(&mut s, id);
    assert_eq!(smoothed["smooth"], true);
    assert_eq!(smoothed["points"], faceted["points"]);
    assert_eq!(smoothed["lines"], faceted["lines"]);
    run(&mut s, "undo", json!({}));
    assert_eq!(exterior(&mut s, id), faceted);
    run(&mut s, "edit_wall_face_shape", set(false));
    run(&mut s, "redo", json!({}));
    assert_eq!(exterior(&mut s, id), smoothed);

    run(&mut s, "add_wall_face_point", json!({"id": id, "face": "exterior", "at": [2400, 1800], "z": 40}));
    run(&mut s, "add_wall_face_split_line", json!({"id": id, "face": "exterior", "a": [1200, 1400], "b": [2400, 1800]}));
    let edited = exterior(&mut s, id);
    assert_eq!(edited["smooth"], true);
    assert_eq!(edited["points"][0], smoothed["points"][0]);
    assert_eq!(edited["lines"][0], smoothed["lines"][0]);
    let mut points = edited["points"].clone();
    points[1]["z"] = json!(60.0);
    run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "exterior", "points": points, "lines": edited["lines"]}));
    let replaced = exterior(&mut s, id);
    assert_eq!(replaced["smooth"], true);
    assert_eq!(replaced["points"], points);
    assert_eq!(replaced["lines"], edited["lines"]);
    run(&mut s, "edit_wall_face_shape", set(false));
    let faceted_again = exterior(&mut s, id);
    assert_eq!(faceted_again["smooth"], false);
    assert_eq!(faceted_again["points"], replaced["points"]);
    assert_eq!(faceted_again["lines"], replaced["lines"]);
}

fn authored_shape(mut shape: WallShape) -> WallShape {
    for parts in [&mut shape.exterior, &mut shape.interior].into_iter().flatten().filter_map(FaceShape::points_mut) {
        for point in &mut parts.points {
            (point.id, point.guid) = Default::default();
        }
        for line in &mut parts.lines {
            (line.id, line.guid) = Default::default();
        }
    }
    shape
}

#[test]
fn a_smooth_face_round_trips_natively_and_through_ifc() {
    let mut s = session();
    run(
        &mut s,
        "type",
        json!({"category": "wall", "name": "Thick", "layers": [
            {"function": "finish", "thickness": 80, "variable": true}, {"function": "structure", "thickness": 220}
        ]}),
    );
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(
        &mut s,
        "edit_wall_face_shape",
        json!({"id": id, "face": "exterior", "smooth": true,
            "points": [{"at": [1200, 1400], "z": 80}], "lines": [{"a": [0, 0], "b": [1200, 1400]}]}),
    );
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": "interior", "at": [2000, 1700], "z": 25}));
    let shape = &wall_of(&s, id).shape;
    assert!(shape.exterior.as_ref().unwrap().is_smooth());
    let text = s.model.to_json().unwrap();
    assert!(text.contains(r#""exterior":{"smooth":{"points""#));
    assert!(text.contains(r#""interior":{"points":{"points""#));
    let (native, skipped) = Model::read(&text).unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(&native.wall(id).unwrap().shape, shape);
    assert_eq!(native.to_json().unwrap(), text);

    for schema in [Schema::Ifc4, Schema::Ifc4x3, Schema::Ifc2x3] {
        let file = crate::ifc::export_as(&s.model, Origin::Internal, schema);
        let body = if schema == Schema::Ifc2x3 { "IFCFACETEDBREP" } else { "IFCTRIANGULATEDFACESET" };
        assert!(file.contains(body), "{schema:?}");
        let imported = crate::import::ifc(file.as_bytes(), "smooth-wall").unwrap();
        assert!(imported.skipped.is_empty(), "{schema:?}: {:?}", imported.skipped);
        let m = &imported.model;
        let (back_id, back) = m.elements.iter().find_map(|(id, e)| if let Element::Wall(w) = e { Some((*id, w)) } else { None }).unwrap();
        assert_eq!(authored_shape(back.shape.clone()), authored_shape(shape.clone()), "{schema:?}");
        assert_eq!(crate::walls::shape::variable_layer(m.type_layers("wall", &back.type_name)), 0, "{schema:?}");
        assert!(near(crate::walls::volume(m, back_id, false), super::volume(&s, id, false), 1.0), "{schema:?}");
        for parts in [&back.shape.exterior, &back.shape.interior].into_iter().flatten().filter_map(FaceShape::points) {
            for (id, guid) in parts.points.iter().map(|p| (p.id, p.guid)).chain(parts.lines.iter().map(|l| (l.id, l.guid))) {
                assert!(!guid.is_nil());
                assert_eq!(m.library.part(id).unwrap().guid, guid);
            }
        }
    }
}

#[test]
fn ifc_smooth_wall_body_keeps_a_closed_piece_for_the_window_to_subtract() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(
        &mut s,
        "edit_wall_face_shape",
        json!({"id": id, "face": "exterior", "smooth": true,
            "points": [{"at": [1200, 1400], "z": 100}, {"at": [3200, 2100], "z": -20}],
            "lines": [{"a": [0, 0], "b": [1200, 1400]}]}),
    );
    run(&mut s, "type", json!({"category": "window", "name": "Partition test", "width": 900, "height": 1200, "sill": 900}));
    run(&mut s, "window", json!({"wall": id, "offset": 2200, "type": "Partition test"}));

    let prisms = crate::walls::prisms_partitioned_at_openings(&s.model, id);
    let meshes = crate::walls::shaped_meshes(&s.model, id, &prisms, None).unwrap();
    assert_eq!(meshes.len(), 5);
    assert!(meshes.iter().all(|tris| !tris.is_empty() && super::closed(tris)));
    let gross = super::volume(&s, id, false);
    let net = super::volume(&s, id, true);
    let mut gross_from_pieces = 0.0;
    let mut cut_piece = 0.0;
    for (prism, mesh) in prisms.iter().zip(&meshes) {
        let volume = crate::walls::shape::volume(mesh);
        gross_from_pieces += volume;
        if prism.bottom.z == 900.0 && prism.top.z == 2100.0 {
            assert!(prism.ring.iter().all(|q| q.0 == 1750.0 || q.0 == 2650.0));
            cut_piece += volume;
        }
    }
    assert!(near(gross_from_pieces, gross, 1.0));
    assert!(near(cut_piece, gross - net, 1.0));

    let file = crate::ifc::export(&s.model);
    let step = crate::step::parse(file.as_bytes()).unwrap();
    let is = |name| step.entities.values().filter(move |e| e.name == name);
    assert_eq!(is("IFCRELVOIDSELEMENT").count(), 1);
    assert_eq!(is("IFCRELFILLSELEMENT").count(), 1);
    let entity = |arg: &crate::step::V| match arg {
        crate::step::V::Ref(id) => &step.entities[id],
        _ => panic!("expected an IFC entity reference"),
    };
    let wall = is("IFCWALL").next().unwrap();
    let crate::step::V::List(representations) = &entity(&wall.args[6]).args[2] else { panic!("expected wall representations") };
    let body = representations.iter().map(entity).find(|e| matches!(e.args.get(1), Some(crate::step::V::Str(s)) if s == "Body")).unwrap();
    assert!(matches!(body.args.get(3), Some(crate::step::V::List(items)) if items.len() == meshes.len()));

    run(&mut s, "door", json!({"wall": id, "offset": 700}));
    let with_door = crate::walls::prisms_partitioned_at_openings(&s.model, id);
    assert!(with_door.len() > prisms.len());
    assert!(with_door.iter().all(|p| p.top.z > p.bottom.z), "the door sill at the base adds no flat shell");
}

#[test]
fn point_shaped_wall_quantities_use_the_rendered_custom_opening() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(
        &mut s,
        "family",
        json!({"name": "Custom void", "category": "window", "types": {"A": {}},
        "parameters": [{"name": "Width", "value": 900}, {"name": "Height", "value": 1200}, {"name": "Sill Height", "value": 900}],
        "forms": [
            {"void": true, "plane": "xz", "profile": [[-450, 0], [450, 0], [450, 1200], [-300, 1200]], "from": -350, "to": 350},
            {"plane": "xz", "profile": [[-450, 0], [450, 0], [450, 1200], [-300, 1200]], "from": -20, "to": 0}
        ]}),
    );
    run(&mut s, "window", json!({"wall": id, "offset": 2200, "family": "Custom void"}));
    assert_eq!(super::volume(&s, id, true), super::volume(&s, id, false));
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": "exterior", "at": [1700, 1500], "z": 80}));
    for smooth in [false, true] {
        run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "exterior", "smooth": smooth}));
        let net = s.model.volume(id).unwrap();
        let gross = super::volume(&s, id, false);
        assert!(gross - net > 250e6, "the custom void removes material, {smooth}: {gross} -> {net}");
        let rendered: f64 = crate::view3d::solids(&s.model)
            .iter()
            .filter(|solid| solid.owner() == id)
            .map(|solid| crate::walls::shape::volume(&solid.triangles()))
            .sum();
        assert!(near(net, rendered, 1.0), "{smooth}: {net} vs {rendered}");
        use crate::step::V;
        let ifc = crate::ifc::export_as(&s.model, Origin::Internal, Schema::Ifc2x3);
        let step = crate::step::parse(ifc.as_bytes()).unwrap();
        let quantity = step
            .entities
            .values()
            .find(|e| e.name == "IFCQUANTITYVOLUME" && matches!(e.args.first(), Some(V::Str(n)) if n == "NetVolume"))
            .unwrap();
        assert!(matches!(quantity.args[3], V::Real(q) if near(q, net / 1e9, 5e-7)));
        let placement = |class| {
            let product = step.entities.values().find(|e| e.name == class).unwrap();
            let V::Ref(id) = product.args[5] else { panic!("expected IFC placement") };
            id
        };
        let wall_at = placement("IFCWALL");
        let opening_at = placement("IFCOPENINGELEMENT");
        let window_at = placement("IFCWINDOW");
        assert_ne!(opening_at, window_at);
        for at in [opening_at, window_at] {
            assert!(matches!(step.entities[&at].args.first(), Some(V::Ref(parent)) if *parent == wall_at));
        }
    }
}

#[test]
fn copying_and_reversing_a_smooth_face_keeps_the_mode_and_manages_part_ids() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(
        &mut s,
        "edit_wall_face_shape",
        json!({"id": id, "face": "exterior", "smooth": true,
            "points": [{"at": [1200, 1400], "z": 80}], "lines": [{"a": [0, 0], "b": [1200, 1400]}]}),
    );
    let old = exterior(&mut s, id);
    run(&mut s, "flip", json!({"ids": [id]}));
    let interior = |s: &mut _, id| run(s, "edit_wall_face_shape", json!({"id": id, "face": "interior"}));
    let flipped = interior(&mut s, id);
    assert_eq!(flipped["smooth"], true);
    assert_eq!(flipped["points"][0]["at"], json!([2800.0, 1400.0]));
    assert_eq!(flipped["lines"][0]["a"], json!([4000.0, 0.0]));
    assert_eq!(flipped["points"][0]["id"], old["points"][0]["id"]);
    assert_eq!(flipped["lines"][0]["guid"], old["lines"][0]["guid"]);

    run(&mut s, "mirror", json!({"ids": [id], "axis": [[0, 0], [0, 1000]], "copy": false}));
    let mirrored = interior(&mut s, id);
    assert_eq!(mirrored["smooth"], true);
    assert_eq!(mirrored["points"], old["points"]);
    assert_eq!(mirrored["lines"], old["lines"]);
    let copy = run(&mut s, "copy", json!({"ids": [id], "by": [0, 5000]}))["ids"][0].as_u64().unwrap();
    let copied = interior(&mut s, copy);
    assert_eq!(copied["smooth"], true);
    for parts in ["points", "lines"] {
        for key in ["id", "guid"] {
            assert_ne!(copied[parts][0][key], mirrored[parts][0][key]);
        }
    }
}
