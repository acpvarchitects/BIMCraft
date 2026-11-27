#![allow(clippy::unwrap_used)]
//! Family form voids that pass through an extrusion's profile.
use bimcraft_core::family::{Family, Piece};
use serde_json::{Value, json};

fn rectangle(lo: [f64; 2], hi: [f64; 2]) -> Value {
    json!([lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]])
}

fn panel(voids: &[Value]) -> Family {
    let mut forms = vec![json!({"profile":rectangle([0.,0.],[1000.,1000.]), "from":0, "to":100})];
    forms.extend_from_slice(voids);
    serde_json::from_value(json!({"forms":forms,"types":{"A":{}}})).unwrap()
}

fn build(family: &Family) -> Piece {
    family.pieces(&family.values("A", &Default::default()).unwrap()).unwrap().remove(0)
}

fn opening(lo: [f64; 2], hi: [f64; 2], from: f64) -> Value {
    json!({"profile":rectangle(lo,hi), "from":from, "to":100, "void":true})
}

#[test]
fn a_through_opening_is_swept_with_the_panel_profile() {
    let family = panel(&[opening([200., 300.], [400., 550.], 0.)]);
    let piece = build(&family);
    // A ring of four outer corners and four inner corners: eight triangles per cap and two per wall.
    assert_eq!(piece.tris.len(), 32);
    assert_eq!((piece.bottom, piece.top), (0., 100.));
}

fn volume(piece: &Piece) -> f64 {
    piece
        .tris
        .iter()
        .map(|[a, b, c]| a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0]))
        .sum::<f64>()
        / 6.
}

#[test]
fn a_through_void_on_an_offset_reversed_plane_is_projected_into_the_panel() {
    // On this plane local x points to world +y, local y to +x and depth down from z = 110.
    let guid = "11111111-2222-3333-4444-555555555555";
    let mut family = panel(&[json!({"host":{"plane":guid},"profile":rectangle([300.,200.],[550.,400.]),"from":0,"to":120,"void":true})]);
    family.planes.push(serde_json::from_value(json!({"guid":guid,"start":[0,0,110],"end":[0,1000,110],"up":[1,0,0]})).unwrap());
    let piece = build(&family);
    assert_eq!(piece.tris.len(), 32);
    assert!((volume(&piece) - 95_000_000.).abs() < 1e-5);
    for corner in [[200., 300., 0.], [400., 550., 100.]] {
        assert!(piece.tris.iter().flatten().any(|v| *v == corner));
    }
}

#[test]
fn a_disjoint_void_leaves_the_other_openings_in_the_swept_profile() {
    let holes = [opening([100., 100.], [240., 300.], -20.), opening([700., 300.], [810., 650.], 0.)];
    let expected = build(&panel(&holes));
    let mut with_miss = holes.to_vec();
    with_miss.insert(1, opening([1100., 300.], [1400., 700.], 50.));
    let actual = build(&panel(&with_miss));
    assert_eq!(expected.tris.len(), 52);
    assert_eq!(expected.tris, actual.tris);
    assert!((volume(&actual) - (1_000_000. - 140. * 200. - 110. * 350.) * 100.).abs() < 1e-5);
}

#[test]
fn the_3d_view_and_exported_ifc_see_the_same_through_opening() {
    use bimcraft_core::{engine::Session, ifc, import, model::Element, view3d};
    let mut family = panel(&[opening([200., 300.], [400., 550.], 0.)]);
    family.forms[0].material = "Concrete".into();
    assert_eq!(build(&family).tris.len(), 32);
    let mut session = Session::new();
    session.execute("family", &json!({"name":"Panel","definition":family})).unwrap();
    let id = session.execute("component", &json!({"family":"Panel","type":"A","at":[0,0]})).unwrap()["id"].as_u64().unwrap();
    let camera = view3d::camera(&session.model, 45., 89., 0.3, 10.);
    let image = view3d::Scene::new(&session.model).render(&camera, &[]);
    for (x, y, expected) in [(300., 400., None), (600., 700., Some(id))] {
        let (px, py, _) = camera.project([x, y, 100.]);
        assert_eq!(image.pick(px, py), expected);
    }
    let step = ifc::export(&session.model);
    assert!(step.contains("IFCBOOLEANRESULT(.DIFFERENCE."));
    assert!(step.contains("Concrete"));
    let imported = import::ifc(step.as_bytes(), "panel.ifc").unwrap();
    assert!(imported.skipped.is_empty(), "{:?}", imported.skipped);
    let (copy, component) = imported
        .model
        .elements
        .iter()
        .find_map(|(&id, e)| match e {
            Element::Component(c) => Some((id, c)),
            _ => None,
        })
        .unwrap();
    let cam = view3d::camera(&imported.model, 45., 89., 0.3, 10.);
    let image = view3d::Scene::new(&imported.model).render(&cam, &[]);
    for (x, y, expected) in [(300., 400., None), (600., 700., Some(copy))] {
        let (px, py, _) = cam.project([x, y, 100.]);
        assert_eq!(image.pick(px, py), expected);
    }
    let pieces = imported.model.component_local_pieces(component);
    assert!(pieces.iter().any(|p| !p.material.is_empty()));
    assert!((pieces.iter().map(volume).sum::<f64>() - 95_000_000.).abs() < 1.);
}
