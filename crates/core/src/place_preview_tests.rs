//! What a placing tool shows before its click (`place_preview`, and the family editor's points): built as the click's command
//! builds it, and nothing, never a panic, for what can't be built.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::adaptive::{Definition, Frame, Plane, WorkPlane, four_point_panel};
use crate::engine::Session;
use crate::family::{PlaneRef, Planes, REF_LEVEL};
use crate::model::{Component, Element, Model};
use crate::place_preview::{self, Ghost, Point};
use crate::view3d::P3;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn near(a: P3, b: P3) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

/// A project with the four-point panel as `Panel`, and a box as `Box`, a loadable family.
fn project() -> Session {
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Panel", "types": {"A": {}}, "adaptive": four_point_panel()}));
    run(
        &mut s,
        "family",
        json!({"name": "Box", "category": "generic", "types": {"T": {}},
               "forms": [{"profile": [[0, 0], [1000, 0], [1000, 600], [0, 600]], "to": 900}]}),
    );
    s
}

fn free(at: P3) -> Point {
    Point { at, node: None }
}

fn placed(s: &Session, id: &Value) -> Component {
    match id.as_u64().and_then(|id| s.model.elements.get(id)) {
        Some(Element::Component(c)) => c.clone(),
        _ => panic!("{id} is no component"),
    }
}

/// Where component `c`'s adaptive points are in the project, in their numbers' order.
fn points(m: &Model, c: &Component) -> Vec<P3> {
    m.adaptive_points(c).into_iter().map(|(_, f)| f.origin).collect()
}

fn triangles(m: &Model, c: &Component) -> Vec<[P3; 3]> {
    m.component_pieces(c).into_iter().flat_map(|p| p.tris).collect()
}

#[test]
fn an_adaptive_preview_stands_as_adaptive_place_places_its_points() {
    let mut s = project();
    let clicked = [[0., 0., 0.], [3000., 500., 0.], [3200., 2500., 0.]];
    let pointer = [-200., 2000., 0.];
    let c = place_preview::adaptive(&s.model, "Panel", "A", None, &clicked.map(free), free(pointer)).expect("a preview");
    let frames: serde_json::Map<String, Value> =
        clicked.iter().chain([&pointer]).enumerate().map(|(k, p)| ((k + 1).to_string(), json!(Frame::at(*p)))).collect();
    let made = run(&mut s, "adaptive_place", json!({"family": "Panel", "type": "A", "placements": [{"adaptive": {"frames": frames}}]}));
    let made = placed(&s, &made["ids"][0]);
    assert_eq!((&c.family, &c.type_name, c.level, c.angle, c.offset), (&made.family, &made.type_name, made.level, made.angle, made.offset));
    assert!((c.at.0 - made.at.0).abs() < 1e-6 && (c.at.1 - made.at.1).abs() < 1e-6, "{:?} {:?}", c.at, made.at);
    let (shown, there) = (points(&s.model, &c), points(&s.model, &made));
    assert_eq!(shown.len(), 4);
    for (a, b) in shown.iter().zip(&there) {
        assert!(near(*a, *b), "shown at {a:?}, placed at {b:?}");
    }
    // Its ghost is the instance's own solids, edged.
    let g = place_preview::ghost(&s.model, &c);
    assert!(!g.tris.is_empty() && !g.edges.is_empty(), "{g:?}");
    assert_eq!(g.tris.len(), triangles(&s.model, &made).len());
}

#[test]
fn the_points_not_clicked_yet_stand_at_the_pointer_and_a_shape_they_squash_draws_nothing() {
    let s = project();
    let pointer = [2000., 1000., 0.];
    let c = place_preview::adaptive(&s.model, "Panel", "A", None, &[free([0., 0., 0.])], free(pointer)).expect("a preview");
    let shown = points(&s.model, &c);
    assert_eq!(shown.len(), 4);
    assert!(near(shown[0], [0., 0., 0.]), "{shown:?}");
    assert!(shown[1..].iter().all(|p| near(*p, pointer)), "the rest at the pointer: {shown:?}");
    // Three points at one place: its profile has a side of no length, so there is nothing to draw.
    assert_eq!(place_preview::ghost(&s.model, &c), Ghost::default());
    // Before the first click, all four at the pointer: built, and nothing to draw either.
    let c = place_preview::adaptive(&s.model, "Panel", "A", None, &[], free(pointer)).expect("a preview");
    assert!(points(&s.model, &c).iter().all(|p| near(*p, pointer)));
    assert_eq!(place_preview::ghost(&s.model, &c), Ghost::default());
}

#[test]
fn a_preview_of_what_cannot_be_placed_is_none_and_never_a_panic() {
    let s = project();
    let ok = free([1000., 0., 0.]);
    let preview =
        |family: &str, ty: &str, clicked: &[Point], pointer: Point| place_preview::adaptive(&s.model, family, ty, None, clicked, pointer);
    assert!(preview("Nothing", "A", &[], ok).is_none(), "an unknown family");
    assert!(preview("Panel", "B", &[], ok).is_none(), "a type it hasn't");
    assert!(preview("Box", "T", &[], ok).is_none(), "a family placed by its point, not by points");
    for bad in [f64::NAN, f64::INFINITY, -1e12] {
        assert!(preview("Panel", "A", &[free([bad, 0., 0.])], ok).is_none(), "a point clicked at {bad}");
        assert!(preview("Panel", "A", &[ok], free([0., 0., bad])).is_none(), "the pointer at {bad}");
    }
    let nowhere = Point { at: [0.; 3], node: Some((999_998, 0, 0)) };
    assert!(preview("Panel", "A", &[nowhere], ok).is_none(), "a node of what is no divided surface");
    let level = s.model.levels()[0].0;
    assert!(place_preview::adaptive(&s.model, "Panel", "A", Some(999_997), &[], ok).is_none(), "a level that isn't one");
    let on = place_preview::adaptive(&s.model, "Panel", "A", Some(level), &[], ok).expect("on the level given");
    assert_eq!(on.level, s.model.guid(level));
    // A component of a family that isn't there, or a type it hasn't: nothing to draw.
    let c = crate::component_of(&s.model, &json!({"family": "Box", "type": "T", "at": [0, 0], "level": level})).expect("a box");
    assert_eq!(place_preview::ghost(&s.model, &Component { family: "Nothing".into(), ..c.clone() }), Ghost::default());
    assert_eq!(place_preview::ghost(&s.model, &Component { type_name: "X".into(), ..c }), Ghost::default());
    // What the component command can't place shows nothing: a point out of range or not a number (JSON has none: null), a
    // height out of range, a type or a family or a level that isn't one.
    let nothing = |extra: Value| {
        let mut p = json!({"family": "Box", "type": "T", "at": [0., 0.], "level": level});
        for (k, v) in extra.as_object().into_iter().flatten() {
            p[k.as_str()] = v.clone();
        }
        crate::component_of(&s.model, &p).map_or(true, |c| place_preview::ghost(&s.model, &c) == Ghost::default())
    };
    for bad in [f64::NAN, f64::NEG_INFINITY, 1e12] {
        assert!(nothing(json!({"at": [bad, 0.]})), "at {bad}");
    }
    assert!(nothing(json!({"offset": 1e12})));
    assert!(nothing(json!({"type": "X"})));
    assert!(nothing(json!({"family": "Nothing"})));
    assert!(nothing(json!({"level": 999_997})), "a level that isn't one");
    assert!(!nothing(json!({})), "a box where it can stand");
}

#[test]
fn a_family_numbering_a_point_past_every_other_previews_nothing_and_never_panics() {
    // Numbers need only differ and not be 0: a file may number a point u32::MAX, and the next is never past it.
    let mut d = four_point_panel();
    for n in &mut d.nodes {
        if let crate::adaptive::Operation::Point { host: crate::adaptive::Host::Adaptive { number, .. }, .. } = &mut n.operation
            && *number == 4
        {
            *number = u32::MAX;
        }
    }
    assert_eq!(d.next_number(), u32::MAX);
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Odd", "types": {"A": {}}, "adaptive": d}));
    assert_eq!(place_preview::adaptive(&s.model, "Odd", "A", None, &[], free([0., 0., 0.])), None);
}

#[test]
fn a_loadable_preview_stands_as_the_component_command_stands_it_and_its_ghost_is_its_solids() {
    let mut s = project();
    let level = s.model.levels()[0].0;
    for offset in [Some(500.), None] {
        let mut p = json!({"family": "Box", "type": "T", "at": [3000., 4000.], "level": level, "angle": 30.});
        if let Some(o) = offset {
            p["offset"] = json!(o);
        }
        let c = crate::component_of(&s.model, &p).expect("a preview");
        let made = run(&mut s, "component", p);
        let made = placed(&s, &made["id"]);
        let key = |c: &Component| (c.family.clone(), c.type_name.clone(), c.level, c.at, c.angle, c.offset, c.mirrored, c.host.is_none());
        assert_eq!(key(&c), key(&made), "{offset:?}");
        let g = place_preview::ghost(&s.model, &c);
        assert_eq!(g.tris, triangles(&s.model, &made));
        // A box: its twelve edges, and none across its faces.
        assert_eq!(g.edges.len(), 12, "{:?}", g.edges);
    }
}

#[test]
fn a_hosted_preview_stands_on_the_plane_or_the_face_the_component_command_hosts_it_on() {
    let mut s = Session::new();
    run(
        &mut s,
        "family",
        json!({"name": "Sign", "types": {"A": {}}, "options": {"work_plane_based": true, "always_vertical": false},
               "forms": [{"profile": [[0, 0], [600, 0], [600, 600], [0, 600]], "to": 50}]}),
    );
    run(
        &mut s,
        "reference_plane",
        json!({"name": "Ramp", "start": [0, 0, 0], "end": [8000, 0, 0], "up": [0, 0.866_025_403_784_438_6, 0.5]}),
    );
    let floor = run(&mut s, "floor", json!({"boundary": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], "offset": 300}));
    for host in [json!({"plane": "Ramp"}), json!({"face": {"element": floor["id"], "face": "top"}})] {
        let p = json!({"family": "Sign", "type": "A", "at": [2000., 3000., 300.], "angle": 15., "host": host});
        let c = crate::component_of(&s.model, &p).unwrap_or_else(|e| panic!("{host}: {e}"));
        let made = run(&mut s, "component", p);
        let made = placed(&s, &made["id"]);
        assert_eq!(c.host, made.host, "{host}");
        assert_eq!((c.level, c.at, c.offset, c.angle, c.tilt), (made.level, made.at, made.offset, made.angle, made.tilt), "{host}");
        let g = place_preview::ghost(&s.model, &c);
        assert!(!g.tris.is_empty(), "{host}");
        assert_eq!(g.tris, triangles(&s.model, &made), "{host}");
    }
}

#[test]
fn a_shape_is_built_once_and_placed_wherever_the_component_stands() {
    let s = project();
    let level = s.model.levels()[0].0;
    let at = |x: f64, y: f64, angle: f64, offset: f64| {
        crate::component_of(
            &s.model,
            &json!({"family": "Box", "type": "T", "at": [x, y], "level": level, "angle": angle, "offset": offset}),
        )
        .expect("a box")
    };
    let first = at(0., 0., 0., 0.);
    let shape = place_preview::Shape::of(&s.model, &first);
    // Moved, turned, raised: the same shape, placed where it now stands.
    for c in [first.clone(), at(3000., -2000., 30., 0.), at(-500., 700., 200., 1200.)] {
        assert!(shape.fits(&s.model, &c));
        assert_eq!(shape.ghost(&s.model, &c), place_preview::ghost(&s.model, &c));
        assert_eq!(shape.pieces(&s.model, &c), s.model.component_pieces(&c));
        let tris = triangles(&s.model, &c);
        let creases: Vec<[P3; 2]> = crate::family::sketch::creases(&tris).into_iter().map(|(a, b)| [a, b]).collect();
        let g = shape.ghost(&s.model, &c);
        assert_eq!(g.edges.len(), creases.len());
        assert!(g.edges.iter().all(|[a, b]| creases.iter().any(|[p, q]| near(*a, *p) && near(*b, *q) || near(*a, *q) && near(*b, *p))));
    }
    // Mirrored, or another type, or another family: another shape.
    assert!(!shape.fits(&s.model, &Component { mirrored: true, ..first.clone() }));
    assert!(!shape.fits(&s.model, &Component { type_name: "X".into(), ..first.clone() }));
    assert!(!shape.fits(&s.model, &Component { family: "Panel".into(), ..first }));
}

#[test]
fn a_point_element_preview_stands_where_its_click_draws_the_point() {
    let d = four_point_panel();
    let none = BTreeMap::new();
    let r = d.evaluate(&none, &d.preview);
    let planes = Planes::default();
    let made = |d: &Definition, id: &str| d.evaluate(&none, &d.preview).origin(id).unwrap_or_else(|| panic!("{id} evaluates"));
    // On Ref. Level: square down onto it.
    let level = WorkPlane::Plane(PlaneRef::Plane(REF_LEVEL));
    let at = [500., 700., 300.];
    let shown = r.point_on(&level, at, planes).expect("shown on the level");
    let mut e = d.clone();
    let id = e.add_point_on(&level, at, &r, planes).expect("drawn");
    assert!(near(shown, made(&e, &id)) && near(shown, [500., 700., 0.]), "{shown:?}");
    // On a point's plane: hosted on it.
    let on_point = WorkPlane::Point { point: "p3".into(), plane: Plane::Xz };
    let shown = r.point_on(&on_point, at, planes).expect("shown on the point's plane");
    let mut e = d.clone();
    let id = e.add_point_on(&on_point, at, &r, planes).expect("drawn");
    assert!(near(shown, made(&e, &id)), "{shown:?}");
    // On a line, and on a closed profile: hosted at the parameter, one past the end at the end.
    for (curve, t) in [("reference", 0.), ("reference", 0.3), ("reference", 1.), ("reference", 1.7), ("outline", 0.6)] {
        let shown = r.point_on_curve(curve, t).unwrap_or_else(|| panic!("shown on {curve} at {t}"));
        let mut e = d.clone();
        let id = e.add_hosted_point(curve, t).expect("hosted");
        assert!(near(shown, made(&e, &id)), "{curve} at {t}: {shown:?}");
    }
    // Nothing for what isn't there, and no panic.
    assert_eq!(r.point_on_curve("nothing", 0.5), None);
    assert_eq!(r.point_on_curve("p1", 0.5), None);
    assert_eq!(r.point_on_curve("reference", f64::NAN), None);
    assert_eq!(r.point_on(&WorkPlane::Point { point: "nothing".into(), plane: Plane::Xy }, at, planes), None);
    assert_eq!(r.point_on(&level, [f64::NAN, 0., 0.], planes), None);
    assert_eq!(r.point_on(&level, [0., 2e9, 0.], planes), None);
}
