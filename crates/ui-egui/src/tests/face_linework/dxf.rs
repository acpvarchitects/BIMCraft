use super::*;
use std::fmt::Write;

const NAME: &str = "Masonry courses";
const VISIBLE_CURVES: usize = 8;

fn masonry_dxf(folder: &std::path::Path) -> std::path::PathBuf {
    let path = folder.join("masonry.dxf");
    let mut dxf = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
         0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n\
         0\nLAYER\n2\nMASONRY\n70\n0\n62\n7\n6\nContinuous\n\
         0\nLAYER\n2\nCONSTRUCTION\n70\n0\n62\n-3\n6\nContinuous\n\
         0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
    );
    for (layer, [ax, ay, bx, by]) in [
        ("MASONRY", [0, 0, 190, 0]),
        ("MASONRY", [0, 24, 190, 24]),
        ("MASONRY", [0, 48, 190, 48]),
        ("MASONRY", [55, 0, 55, 24]),
        ("MASONRY", [130, 0, 130, 24]),
        ("MASONRY", [90, 24, 90, 48]),
        ("CONSTRUCTION", [0, 0, 190, 90]),
    ] {
        write!(dxf, "0\nLINE\n8\n{layer}\n10\n{ax}\n20\n{ay}\n11\n{bx}\n21\n{by}\n").unwrap();
    }
    dxf.push_str(
        "0\nARC\n8\nMASONRY\n10\n142\n20\n49\n40\n20\n50\n0\n51\n180\n\
         0\nCIRCLE\n8\nMASONRY\n10\n36\n20\n73\n40\n11\n\
         0\nLINE\n8\nMASONRY\n10\n20\n20\n20\n11\n20.05\n21\n20\n\
         0\nTEXT\n8\nMASONRY\n10\n0\n20\n95\n40\n10\n1\nNorth\n0\nENDSEC\n0\nEOF\n",
    );
    std::fs::write(&path, dxf).unwrap();
    path
}

fn import_masonry(h: &mut Harness<BimApp>) -> Id {
    let folder = tempfile::tempdir().unwrap();
    let path = masonry_dxf(folder.path());
    h.state_mut()
        .session
        .execute("import_cad", &json!({"path": path, "name": NAME, "position": "origin", "at": [12500, 21000], "scale": 8, "angle": 17}))
        .unwrap()["id"]
        .as_u64()
        .unwrap()
}

fn start_placement(h: &mut Harness<BimApp>, id: Id) {
    press(h, "Place DXF");
    press(h, &format!("{NAME} · {id}"));
}

fn field_number(h: &Harness<BimApp>, label: &str) -> f64 {
    h.get_by_role_and_label(Role::TextInput, label).value().unwrap().parse().unwrap()
}

fn set_transform(h: &mut Harness<BimApp>) {
    type_role(h, Role::TextInput, "Scale", "10");
    type_role(h, Role::TextInput, "Rotation", "0");
}

fn shows_segment(h: &Harness<BimApp>, a: Pos2, b: Pos2) -> bool {
    fn contains(shape: &egui::Shape, a: Pos2, b: Pos2) -> bool {
        let matches = |p: Pos2, q: Pos2| (p.distance(a) < 6.0 && q.distance(b) < 6.0) || (p.distance(b) < 6.0 && q.distance(a) < 6.0);
        match shape {
            egui::Shape::LineSegment { points: [p, q], .. } => matches(*p, *q),
            egui::Shape::Path(path) => path.points.windows(2).any(|p| matches(p[0], p[1])),
            egui::Shape::Vec(shapes) => shapes.iter().any(|shape| contains(shape, a, b)),
            _ => false,
        }
    }

    h.output().shapes.iter().any(|shape| contains(&shape.shape, a, b))
}

#[test]
fn place_dxf_on_a_face_previews_then_records_visible_curves_in_one_undo_step() {
    let mut h = wide(WALL);
    let host = ids(&h, "wall")[0];
    let cad = import_masonry(&mut h);
    let Some(Element::CadImport(import)) = h.state().session.model.elements.get(cad) else { panic!("CAD import is missing") };
    assert!(import.hidden.contains("CONSTRUCTION"));
    let import = import.clone();
    let view = h.state_mut().session.execute("elevation", &json!({"on": host, "at": [3000, 3000]})).unwrap()["id"].as_u64().unwrap();
    h.state_mut().open_sheet(Sheet::Section(view));
    h.run();
    let mid = point(&h, P2(3000., 1500.)) - h.state().canvas.rect.min;
    let centre = h.state().canvas.view(view).unwrap().mm((mid.x, mid.y));
    h.state_mut().canvas.set_view(view, centre.0, centre.1, 0.135);
    h.run();
    start(&mut h);
    choose(&mut h, "Line Style", "Wide Lines");
    let history = h.state().session.history().len();
    let anchor = P2(4200.0, 1000.0);

    start_placement(&mut h, cad);
    assert_eq!(field_number(&h, "Scale"), import.scale);
    assert_eq!(field_number(&h, "Rotation"), 0.);
    assert!(h.query_by_label("Only visible lines, polylines, arcs and circles are placed. (2)").is_some());
    type_role(&mut h, Role::TextInput, "Scale", "40");
    h.run();
    assert!(h.query_by_label("Only visible lines, polylines, arcs and circles are placed. (1)").is_some());
    set_transform(&mut h);
    let a = point(&h, anchor);
    let b = point(&h, anchor + P2(-1900.0, 0.0));
    assert!(b.x > a.x, "the imported +X direction must extend rightward in the exterior elevation");
    h.hover_at(a);
    h.run();
    assert!(shows_segment(&h, a, b), "the uncommitted bottom course follows the cursor");
    assert!(h.state().sketch.as_ref().unwrap().lines.is_empty());
    assert_eq!(h.state().session.history().len(), history);
    picture(&mut h, "sl3-dxf-preview");

    key(&mut h, Key::Escape);
    assert!(h.query_by_role_and_label(Role::TextInput, "Scale").is_none());
    assert!(h.state().sketch.as_ref().unwrap().lines.is_empty());
    assert!(!shows_segment(&h, a, b));

    start_placement(&mut h, cad);
    set_transform(&mut h);
    on_wall(&mut h, anchor);
    assert_eq!(h.state().sketch.as_ref().unwrap().lines.len(), VISIBLE_CURVES);
    assert_eq!(h.state().session.history().len(), history);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert!(h.state().sketch.as_ref().unwrap().lines.is_empty(), "one local Undo takes back the whole placement");
    assert_eq!(h.state().session.history().len(), history);

    start_placement(&mut h, cad);
    set_transform(&mut h);
    on_wall(&mut h, anchor);
    press(&mut h, "Finish Edit Mode");
    let (id, made) = selected(&h);
    assert_eq!(made.curves.len(), VISIBLE_CURVES);
    assert!(made.curves.iter().any(|curve| matches!(curve, Curve::Circle { centre, radius }
        if centre.dist(anchor + P2(-360.0, 730.0)) < 15.0 && (radius - 110.0).abs() < 1e-6)));
    assert_eq!(h.state().session.history().len(), history + 1);
    assert_eq!(h.state().session.model.elements.get(cad), Some(&Element::CadImport(import.clone())));
    picture(&mut h, "sl3-dxf-placed");

    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert!(h.state().session.model.elements.get(id).is_none());
    assert_eq!(h.state().session.model.elements.get(cad), Some(&Element::CadImport(import)));
}

#[test]
fn place_dxf_on_a_3d_face_at_1280_and_cancel_leaves_the_project_intact() {
    let mut h = app(WALL);
    let cad = import_masonry(&mut h);
    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    let mut camera = h.state().orbit.camera.unwrap();
    (camera.azimuth, camera.elevation, camera.scale) = (70.0, 15.0, 0.125);
    camera.target = [3000., 100., 1500.];
    h.state_mut().orbit.camera = Some(camera);
    h.run();
    start(&mut h);
    let model = h.state().session.model.clone();
    let history = h.state().session.history().len();

    assert!(h.ctx.content_rect().contains_rect(h.get_by_label("Place DXF").rect()));
    start_placement(&mut h, cad);
    let app = h.state();
    assert!(app.view_rect.contains_rect(app.options_rect), "placement bar {:?} exceeds the view {:?}", app.options_rect, app.view_rect);
    for label in ["Scale", "Rotation"] {
        let field = h.get_by_role_and_label(Role::TextInput, label);
        assert!(h.ctx.content_rect().contains_rect(field.rect()), "{label} is clipped at 1280 pixels");
    }
    set_transform(&mut h);
    let anchor = P2(4200.0, 1000.0);
    let at = point(&h, anchor);
    h.hover_at(at);
    h.run();
    picture(&mut h, "sl3-dxf-3d");
    on_wall(&mut h, anchor);
    assert_eq!(h.state().sketch.as_ref().unwrap().lines.len(), VISIBLE_CURVES);

    press(&mut h, "Cancel Edit Mode");
    assert!(h.state().sketch.is_none());
    assert!(Arc::ptr_eq(&model, &h.state().session.model));
    assert_eq!(h.state().session.history().len(), history);
}
