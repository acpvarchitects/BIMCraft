//! Copies keep their relations (`copy_set`): what points at an element copied with it points at the copy, what points at one
//! that isn't keeps the original. Copy and Paste take the same step, so each relation is checked through both.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::model::{Element, Finish, Guid, Id};

fn run(s: &mut Session, c: &str, p: Value) -> Value {
    s.execute(c, &p).unwrap_or_else(|e| panic!("{c} {p}: {e}"))
}

fn ids(v: &Value) -> Vec<Id> {
    v["ids"].as_array().map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default()
}

fn id_of(v: &Value) -> Id {
    v["id"].as_u64().or_else(|| v["ids"][0].as_u64()).unwrap_or_else(|| panic!("no id in {v}"))
}

fn guid(s: &Session, id: Id) -> Guid {
    s.model.guid(id)
}

/// How a test copies: with Copy, or through the clipboard (a paste by hand in Level 1's plan).
#[derive(Clone, Copy, Debug)]
enum Way {
    Copy,
    Paste,
}

const WAYS: [Way; 2] = [Way::Copy, Way::Paste];

/// `ids` copied `by` the way `way` says: the copies made, in no particular order.
fn copied(s: &mut Session, way: Way, ids: &[Id], by: [f64; 2]) -> Vec<Id> {
    match way {
        Way::Copy => self::ids(&run(s, "copy", json!({"ids": ids, "by": by}))),
        Way::Paste => {
            run(s, "copy_to_clipboard", json!({"ids": ids, "view": 100000}));
            self::ids(&run(s, "paste", json!({"view": 100000, "by": by})))
        }
    }
}

/// The copy among `made` of the category `category` that isn't `but`.
fn one_of(s: &Session, made: &[Id], category: &str) -> Id {
    let of: Vec<Id> = made.iter().copied().filter(|id| s.model.elements.get(*id).is_some_and(|e| e.category() == category)).collect();
    assert_eq!(of.len(), 1, "one {category} among {made:?}");
    of[0]
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Value {
    json!([[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
}

fn wall(s: &mut Session, a: [f64; 2], b: [f64; 2]) -> Id {
    id_of(&run(s, "wall", json!({"points": [a, b]})))
}

#[test]
fn a_wall_attached_to_a_roof_is_attached_to_the_roofs_copy_when_both_are_copied_else_to_the_roof() {
    for way in WAYS {
        let mut s = Session::new();
        let w = wall(&mut s, [0.0, 0.0], [6000.0, 0.0]);
        let roof = id_of(&run(&mut s, "roof", json!({"boundary": rect(-500.0, -500.0, 7000.0, 5000.0), "slope": 0, "offset": 3500})));
        run(&mut s, "modify", json!({"id": w, "attach_top": roof}));
        let made = copied(&mut s, way, &[w, roof], [0.0, 20000.0]);
        let (cw, cr) = (one_of(&s, &made, "wall"), one_of(&s, &made, "roof"));
        assert_eq!(s.model.wall(cw).and_then(|x| x.attach_top), Some(guid(&s, cr)), "{way:?}");
        let made = copied(&mut s, way, &[w], [0.0, -20000.0]);
        let cw = one_of(&s, &made, "wall");
        assert_eq!(s.model.wall(cw).and_then(|x| x.attach_top), Some(guid(&s, roof)), "{way:?}: alone, it keeps the roof");
    }
}

#[test]
fn a_column_attached_to_a_floor_over_it_follows_the_floors_copy() {
    for way in WAYS {
        let mut s = Session::new();
        let fl = id_of(&run(&mut s, "floor", json!({"boundary": rect(0.0, 0.0, 4000.0, 4000.0), "offset": 3200})));
        let co = id_of(&run(&mut s, "column", json!({"at": [2000, 2000]})));
        run(&mut s, "modify", json!({"id": co, "attach_top": fl}));
        let g = guid(&s, fl);
        let top = |s: &Session, id: Id| s.model.elements.get(id).and_then(Element::column).and_then(|c| c.attach_top);
        assert_eq!(top(&s, co), Some(g));
        let made = copied(&mut s, way, &[fl, co], [10000.0, 0.0]);
        let (cf, cc) = (one_of(&s, &made, "floor"), one_of(&s, &made, "column"));
        assert_eq!(top(&s, cc), Some(guid(&s, cf)), "{way:?}");
        let made = copied(&mut s, way, &[co], [-10000.0, 0.0]);
        assert_eq!(top(&s, one_of(&s, &made, "column")), Some(g), "{way:?}: alone, it keeps the floor");
    }
}

#[test]
fn a_roof_joined_to_another_joins_the_others_copy_when_both_are_copied_else_the_other() {
    for way in WAYS {
        let mut s = Session::new();
        let a = id_of(&run(&mut s, "roof", json!({"boundary": rect(0.0, 0.0, 6000.0, 6000.0), "slope": 30, "overhang": 0})));
        let b = id_of(&run(&mut s, "roof", json!({"boundary": rect(2000.0, 2000.0, 1500.0, 1500.0), "slope": 30, "overhang": 0})));
        let ga = guid(&s, a);
        if let Some(Element::Roof(r)) = s.model_mut().elements.get_mut(b) {
            r.join = Some(ga);
        }
        let made = copied(&mut s, way, &[a, b], [20000.0, 0.0]);
        let joined: Vec<Option<Guid>> = made
            .iter()
            .filter_map(|id| match s.model.elements.get(*id) {
                Some(Element::Roof(r)) => Some(r.join),
                _ => None,
            })
            .collect();
        let copies: Vec<Guid> = made.iter().map(|id| guid(&s, *id)).collect();
        assert!(joined.iter().flatten().all(|g| copies.contains(g)) && joined.iter().flatten().count() == 1, "{way:?}: {joined:?}");
        let made = copied(&mut s, way, &[b], [-20000.0, 0.0]);
        let Some(Element::Roof(r)) = s.model.elements.get(made[0]) else { panic!() };
        assert_eq!(r.join, Some(ga), "{way:?}: alone, it keeps joining the roof");
    }
}

#[test]
fn a_room_copied_with_its_finishes_is_connected_to_their_copies_not_to_new_ones() {
    for way in WAYS {
        let mut s = Session::new();
        run(
            &mut s,
            "type",
            json!({"category": "room", "name": "Finished", "floor": "Generic - 200mm", "floor_offset": 50, "ceiling": "Generic - 20mm", "ceiling_offset": 2400}),
        );
        let mut take = ids(&run(&mut s, "wall", json!({"points": rect(0.0, 0.0, 4000.0, 3000.0), "closed": true})));
        let room = id_of(&run(&mut s, "room", json!({"point": [2000, 1500], "type": "Finished"})));
        let Some(Element::Room(r)) = s.model.elements.get(room) else { panic!() };
        let (Finish::Connected(fl), Finish::Connected(cl)) = (r.floor, r.ceiling) else { panic!("{r:?}") };
        take.extend([room, s.model.elements.id(fl).unwrap(), s.model.elements.id(cl).unwrap()]);
        let floors = |s: &Session| s.model.elements.values().filter(|e| e.category() == "floor").count();
        let made = copied(&mut s, way, &take, [10000.0, 0.0]);
        let (cr, cf, cc) = (one_of(&s, &made, "room"), one_of(&s, &made, "floor"), one_of(&s, &made, "ceiling"));
        let Some(Element::Room(r)) = s.model.elements.get(cr) else { panic!() };
        assert_eq!((r.floor, r.ceiling), (Finish::Connected(guid(&s, cf)), Finish::Connected(guid(&s, cc))), "{way:?}");
        assert_eq!(floors(&s), 2, "{way:?}: no third floor made for the copy");
    }
}

#[test]
fn a_bar_follows_the_copy_of_what_it_reinforces_and_copied_alone_stays_in_it() {
    for way in WAYS {
        let mut s = Session::new();
        let fl = id_of(&run(&mut s, "floor", json!({"boundary": rect(0.0, 0.0, 6000.0, 4000.0)})));
        let bar = id_of(&run(&mut s, "rebar", json!({"points": [[100, 1000, -100], [5900, 1000, -100]], "diameter": 12, "host": fl})));
        let made = copied(&mut s, way, &[fl, bar], [0.0, 8000.0]);
        let (cf, cb) = (one_of(&s, &made, "floor"), one_of(&s, &made, "rebar"));
        let host = |s: &Session, id: Id| match s.model.elements.get(id) {
            Some(Element::Rebar(r)) => r.host,
            other => panic!("{other:?}"),
        };
        assert_eq!(host(&s, cb), Some(guid(&s, cf)), "{way:?}");
        let made = copied(&mut s, way, &[bar], [0.0, 50.0]);
        assert_eq!(host(&s, one_of(&s, &made, "rebar")), Some(guid(&s, fl)), "{way:?}: alone, it stays in the floor");
    }
}

#[test]
fn a_board_supplied_from_another_is_supplied_from_its_copy_when_both_are_copied_else_from_the_other() {
    for way in WAYS {
        let mut s = Session::new();
        let board = |s: &mut Session, at: [i32; 2]| {
            id_of(&run(s, "component", json!({"family": "Distribution Board", "type": "12 circuits", "at": at})))
        };
        let (main, sub) = (board(&mut s, [0, 0]), board(&mut s, [2000, 0]));
        run(&mut s, "panel", json!({"id": main, "distribution": "230/400 V", "mains": 125, "slots": 36}));
        run(&mut s, "panel", json!({"id": sub, "distribution": "230/400 V", "mains": 40, "slots": 12, "supply_from": main}));
        let supply = |s: &Session, id: Id| match s.model.elements.get(id) {
            Some(Element::Component(c)) => c.panel.as_ref().and_then(|p| p.supply_from),
            other => panic!("{other:?}"),
        };
        let made = copied(&mut s, way, &[main, sub], [0.0, 6000.0]);
        let copies: Vec<Guid> = made.iter().map(|id| guid(&s, *id)).collect();
        let fed: Vec<Guid> = made.iter().filter_map(|id| supply(&s, *id)).collect();
        assert_eq!(fed.len(), 1, "{way:?}");
        assert!(copies.contains(&fed[0]), "{way:?}: the sub-board's copy is fed by the main board's copy");
        let made = copied(&mut s, way, &[sub], [0.0, -6000.0]);
        assert_eq!(supply(&s, made[0]), Some(guid(&s, main)), "{way:?}: alone, the main board still feeds it");
    }
}

#[test]
fn a_framing_member_belongs_to_the_copy_of_its_system_and_copied_alone_to_none() {
    for way in WAYS {
        let mut s = Session::new();
        let fl = id_of(&run(&mut s, "floor", json!({"boundary": rect(0.0, 0.0, 6000.0, 4000.0)})));
        let sys = id_of(&run(&mut s, "framing_system", json!({"name": "Deck", "kind": "joists", "host": fl})));
        let made = run(
            &mut s,
            "framing_members",
            json!({"system": sys, "members": [{"key": "joist/0", "role": "joist", "start": [0, 1000, -100], "end": [6000, 1000, -100],
                   "width": 45, "depth": 200, "width_axis": [0, 1, 0], "depth_axis": [0, 0, 1]}]}),
        );
        let joist = made["members"][0]["id"].as_u64().unwrap_or_else(|| panic!("{made}"));
        let member = |s: &Session, id: Id| match s.model.elements.get(id) {
            Some(Element::FramingMember(m)) => (m.host, m.system),
            other => panic!("{other:?}"),
        };
        assert_eq!(member(&s, joist), (Some(guid(&s, fl)), Some(guid(&s, sys))));
        let made = copied(&mut s, way, &[fl, sys, joist], [0.0, 10000.0]);
        let copies: Vec<Guid> = made.iter().map(|id| guid(&s, *id)).collect();
        let cj = made.iter().copied().find(|id| matches!(s.model.elements.get(*id), Some(Element::FramingMember(_)))).unwrap();
        let (host, system) = member(&s, cj);
        assert!(host.is_some_and(|g| copies.contains(&g)) && system.is_some_and(|g| copies.contains(&g)), "{way:?}: {host:?} {system:?}");
        let made = copied(&mut s, way, &[joist], [0.0, 400.0]);
        assert_eq!(member(&s, made[0]), (Some(guid(&s, fl)), None), "{way:?}: alone, it frames the floor still, in no system");
    }
}

#[test]
fn a_join_and_a_cut_to_what_isnt_copied_stay_with_the_original_and_between_copies_go_to_the_copies() {
    for way in WAYS {
        let mut s = Session::new();
        let a = id_of(&run(&mut s, "floor", json!({"boundary": rect(0.0, 0.0, 6000.0, 4000.0), "offset": 0})));
        let b = id_of(&run(&mut s, "floor", json!({"boundary": rect(3000.0, 0.0, 6000.0, 4000.0), "offset": 0})));
        run(&mut s, "join_geometry", json!({"first": a, "second": b}));
        let joined_by = |s: &Session, id: Id| s.model.elements.get(id).map(|e| e.joined_by().to_vec()).unwrap_or_default();
        assert_eq!(joined_by(&s, b), vec![guid(&s, a)]);
        let made = copied(&mut s, way, &[a, b], [0.0, 10000.0]);
        let copies: Vec<Guid> = made.iter().map(|id| guid(&s, *id)).collect();
        let lists: Vec<Vec<Guid>> = made.iter().map(|id| joined_by(&s, *id)).filter(|l| !l.is_empty()).collect();
        assert!(lists.len() == 1 && lists[0].len() == 1 && copies.contains(&lists[0][0]), "{way:?}: {lists:?}");
        // The one cut copied alone: still cut by the original.
        let made = copied(&mut s, way, &[b], [0.0, -10000.0]);
        assert_eq!(joined_by(&s, made[0]), vec![guid(&s, a)], "{way:?}");
    }
}

#[test]
fn a_floor_made_from_a_mass_marks_the_masss_copy_when_both_are_copied_and_copied_alone_is_an_ordinary_floor() {
    for way in WAYS {
        let mut s = Session::new();
        let mass = id_of(&run(&mut s, "mass", json!({"boundary": rect(0.0, 0.0, 6000.0, 4000.0), "height": 6000})));
        let floors = ids(&run(&mut s, "mass_floors", json!({"mass": mass})));
        let fl = floors[0];
        let mark = |s: &Session, id: Id| {
            s.model
                .elements
                .get(id)
                .and_then(Element::params)
                .and_then(|p| p.get(crate::massing::FLOOR))
                .and_then(Value::as_object)
                .and_then(|o| crate::massing::mark(o, "mass"))
        };
        assert_eq!(mark(&s, fl), Some(guid(&s, mass)));
        let made = copied(&mut s, way, &[mass, fl], [20000.0, 0.0]);
        let (cm, cf) = (one_of(&s, &made, "mass"), one_of(&s, &made, "floor"));
        assert_eq!(mark(&s, cf), Some(guid(&s, cm)), "{way:?}");
        let made = copied(&mut s, way, &[fl], [-20000.0, 0.0]);
        assert_eq!(mark(&s, one_of(&s, &made, "floor")), None, "{way:?}: alone, it isn't the mass's");
    }
}

/// A small box family placed on faces.
fn light(s: &mut Session) {
    run(
        s,
        "family",
        json!({"name": "Light", "category": "generic", "types": {"A": {}}, "options": {"work_plane_based": true},
               "forms": [{"profile": [[-200, -200], [200, -200], [200, 200], [-200, 200]], "to": 100}]}),
    );
}

/// A light on wall `w`'s exterior, `along` from its start, 1200 up.
fn on_wall(s: &mut Session, w: Id, along: f64) -> Id {
    light(s);
    id_of(&run(s, "component", json!({"family": "Light", "at": [along, 900, 1200], "host": {"face": {"element": w, "face": "exterior"}}})))
}

#[test]
fn a_component_on_a_wall_face_copied_without_its_wall_is_pasted_on_that_wall_not_left_out() {
    let mut s = Session::new();
    let w = wall(&mut s, [0.0, 0.0], [6000.0, 0.0]);
    let c = on_wall(&mut s, w, 2000.0);
    run(&mut s, "copy_to_clipboard", json!({"ids": [c], "view": 100000}));
    let out = run(&mut s, "paste", json!({"view": 100000, "by": [1000, 0]}));
    let made = ids(&out);
    assert_eq!(made.len(), 1, "{out}");
    let Some(Element::Component(cp)) = s.model.elements.get(made[0]) else { panic!() };
    assert_eq!(cp.host.map(|h| h.host.guid()), Some(guid(&s, w)), "{out}");
}
