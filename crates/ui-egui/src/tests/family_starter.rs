//! A new window's host cut survives sketch editing, loading and placement.
use super::family_views::{editor, view};
use super::*;
use bimcraft_core::family::views::{Side, Which};
use bimcraft_core::render::{self, POCHE, View};
use bimcraft_core::step::{self, V};

#[test]
fn the_starter_void_can_be_edited_and_still_cuts_a_project_wall() {
    let mut h = wide(r#"wall {"points":[[0,0],[6000,0]]}"#);
    new_family_of(&mut h, "Window");
    type_into(&mut h, "Family name", "Starter Window");
    key(&mut h, Key::Enter);
    let front = Some(Which::Elevation(Side::Front));
    view(&mut h, front);
    let refs = |h: &Harness<BimApp>| editor(h).dimensions.iter().map(|d| (d.guid, d.refs.clone())).collect::<Vec<_>>();
    let before = refs(&h);
    h.get_by_label("4. Extrusion (void)").scroll_to_me();
    h.run();
    press(&mut h, "4. Extrusion (void)");
    press(&mut h, "Edit Extrusion");
    assert_eq!(editor(&h).views.shown, front);
    assert!(editor(&h).sketching());
    assert_eq!(editor(&h).sketch.as_ref().unwrap().sketch.lines.len(), 4);
    let locks = editor(&h).sketch_padlocks_shown();
    assert_eq!(locks.len(), 4);
    assert!(locks.iter().all(|(_, lock)| matches!(lock, crate::editor::sketch::Padlock::Had(_))));
    press(&mut h, "Finish Edit Mode");
    assert!(!editor(&h).sketching());
    assert_eq!(refs(&h), before);
    let family = editor(&h).draft_family().unwrap();
    assert_eq!(family.host_voids(&family.values("900", &Default::default()).unwrap()).unwrap().len(), 1);

    press(&mut h, "Load into Project and Close");
    assert!(h.state().active_family().is_none());
    let session = &mut h.state_mut().session;
    session.execute("window", &json!({"at":[3000,0],"family":"Starter Window","type":"900"})).unwrap();
    let viewport = View { scale: 0.25, cx: 3000., cy: 0., width: 800, height: 200, angle: 0. };
    let drawing = render::draw(&session.model, 100000, viewport);
    let rgba = render::rgba(&drawing, None).unwrap();
    let pixel = |p| {
        let (x, y) = viewport.px(p);
        let i = (y.round() as usize * viewport.width as usize + x.round() as usize) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    let poche = [POCHE.0, POCHE.1, POCHE.2];
    assert_eq!(pixel(P2(4000., 60.)), poche, "wall beyond the jamb");
    assert_ne!(pixel(P2(3000., 60.)), poche, "opening clear of the centre panel");

    let file = step::parse(bimcraft_core::ifc::export(&session.model).as_bytes()).unwrap();
    let mut openings = file.entities.values().filter(|e| e.name == "IFCOPENINGELEMENT");
    let opening = openings.next().expect("the window's opening");
    assert!(openings.next().is_none());
    let entity = |v: &V| match v {
        V::Ref(id) => &file.entities[id],
        other => panic!("expected entity reference, got {other:?}"),
    };
    let shape = entity(&opening.args[6]);
    assert_eq!(shape.name, "IFCPRODUCTDEFINITIONSHAPE");
    let V::List(reps) = &shape.args[2] else { panic!("expected shape representations") };
    let body = reps.iter().map(entity).find(|r| r.args.get(1) == Some(&V::Str("Body".into()))).expect("the opening body");
    assert_eq!(body.name, "IFCSHAPEREPRESENTATION");
    let V::List(items) = &body.args[3] else { panic!("expected body items") };
    assert_eq!(items.len(), 1);
    assert_eq!(entity(&items[0]).name, "IFCTRIANGULATEDFACESET");
}
