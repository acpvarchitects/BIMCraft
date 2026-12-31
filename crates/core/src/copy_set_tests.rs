//! Copies keep their relations (`copy_set`): what points at an element copied with it points at the copy, what points at one
//! that isn't keeps the original. Copy and Paste take the same step, so each relation is checked through both.

use std::collections::BTreeSet;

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

/// Two walls running north, apart and not joined: the west one's centre at x = 0, the east one's at x = 2000; and a dimension
/// between their centre lines, south of them, locked.
fn locked_pair(s: &mut Session) -> (Id, Id, Id) {
    let a = wall(s, [0.0, 0.0], [0.0, 4000.0]);
    let b = wall(s, [2000.0, 0.0], [2000.0, 4000.0]);
    let d = id_of(&run(s, "dimension", json!({"refs": [{"id": a}, {"id": b}], "at": [1000, -1000]})));
    run(s, "dimension_constraint", json!({"id": d, "locked": [0]}));
    (a, b, d)
}

fn dimensions(s: &Session) -> Vec<crate::model::Dimension> {
    s.model
        .elements
        .values()
        .filter_map(|e| match e {
            Element::Dimension(d) => Some(d.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_lock_between_two_walls_copied_together_comes_along_unselected_between_the_copies() {
    let mut s = Session::new();
    let (a, b, _) = locked_pair(&mut s);
    let out = run(&mut s, "copy", json!({"ids": [a, b], "by": [0, 10000]}));
    let made = ids(&out);
    assert_eq!(made.len(), 3, "two walls and the lock between them: {out}");
    let copies: Vec<Guid> = made.iter().map(|id| guid(&s, *id)).collect();
    let d = dimensions(&s).into_iter().find(|d| d.refs.iter().all(|r| copies.contains(&r.id))).expect("a dimension between the copies");
    assert_eq!(d.locked.len(), 1, "still locked");
    assert!(out.get("dropped").is_none(), "{out}");
}

#[test]
fn a_lock_to_a_wall_not_copied_stays_where_it_still_holds_and_is_dropped_where_it_would_move_the_original() {
    let mut s = Session::new();
    let (a, b, _) = locked_pair(&mut s);
    let x = |s: &Session, id: Id| s.model.wall(id).map(|w| (w.start, w.end));
    let (was_a, was_b) = (x(&s, a), x(&s, b));
    // Along the walls: the copy is as far from the east wall as the original, so the lock holds and comes along.
    let out = run(&mut s, "copy", json!({"ids": [a], "by": [0, 6000]}));
    let made = ids(&out);
    assert_eq!(made.len(), 2, "the wall and its lock: {out}");
    assert!(out.get("dropped").is_none());
    let cw = guid(&s, one_of(&s, &made, "wall"));
    assert!(dimensions(&s).iter().any(|d| d.refs.iter().any(|r| r.id == cw) && d.refs.iter().any(|r| r.id == guid(&s, b))));
    // Across: the copy is 1500 from the east wall; the lock no longer holds and is dropped, the east wall staying put.
    let out = run(&mut s, "copy", json!({"ids": [a], "by": [500, -9000]}));
    assert_eq!(out["dropped"], 1, "{out}");
    assert_eq!(ids(&out).len(), 1, "only the wall: {out}");
    assert_eq!((x(&s, a), x(&s, b)), (was_a, was_b), "no original moved");
    // And moving the copy afterwards moves nothing else either.
    let cw = ids(&out)[0];
    run(&mut s, "move", json!({"ids": [cw], "by": [300, 0]}));
    assert_eq!((x(&s, a), x(&s, b)), (was_a, was_b), "no original moved");
}

#[test]
fn a_selected_locked_dimension_to_what_isnt_copied_that_no_longer_holds_is_copied_unlocked() {
    let mut s = Session::new();
    let (a, b, d) = locked_pair(&mut s);
    let was_b = s.model.wall(b).map(|w| w.start);
    let out = run(&mut s, "copy", json!({"ids": [a, d], "by": [700, 0]}));
    assert_eq!(out["dropped"], 1, "{out}");
    let made = ids(&out);
    let cd = one_of(&s, &made, "dimension");
    let Some(Element::Dimension(copy)) = s.model.elements.get(cd) else { panic!() };
    assert!(copy.locked.is_empty() && !copy.equal, "{copy:?}");
    assert_eq!(s.model.wall(b).map(|w| w.start), was_b);
}

#[test]
fn an_equal_string_to_a_wall_not_copied_comes_along_only_where_it_stays_equal() {
    let mut s = Session::new();
    let a = wall(&mut s, [0.0, 0.0], [0.0, 4000.0]);
    let m = wall(&mut s, [1000.0, 0.0], [1000.0, 4000.0]);
    let b = wall(&mut s, [2000.0, 0.0], [2000.0, 4000.0]);
    let d = id_of(&run(&mut s, "dimension", json!({"refs": [{"id": a}, {"id": m}, {"id": b}], "at": [1000, -1000]})));
    run(&mut s, "dimension_constraint", json!({"id": d, "equal": true}));
    let before = s.model.wall(b).cloned();
    let out = run(&mut s, "copy", json!({"ids": [a, m], "by": [0, 8000]}));
    assert!(out.get("dropped").is_none(), "{out}");
    assert_eq!(ids(&out).len(), 3, "the two walls and the string: {out}");
    let out = run(&mut s, "copy", json!({"ids": [a, m], "by": [200, -8000]}));
    assert_eq!(out["dropped"], 1, "{out}");
    // The string selected too: its copy measures without its EQ, and reads its lengths.
    let out = run(&mut s, "copy", json!({"ids": [a, m, d], "by": [200, -16000]}));
    let Some(Element::Dimension(copy)) = s.model.elements.get(one_of(&s, &ids(&out), "dimension")) else { panic!("{out}") };
    assert!(!copy.equal && !copy.equality && out["dropped"] == 1, "{copy:?}");
    assert_eq!(s.model.wall(b).cloned(), before, "the wall not copied stays where it is");
}

#[test]
fn an_align_lock_to_a_wall_not_copied_comes_along_only_while_the_copy_stays_on_the_line() {
    let mut s = Session::new();
    let a = wall(&mut s, [0.0, 0.0], [0.0, 4000.0]);
    let b = wall(&mut s, [500.0, 6000.0], [500.0, 9000.0]);
    run(&mut s, "align", json!({"id": b, "reference": [[0, 0], [0, 4000]], "line": [[500, 6000], [500, 9000]], "lock": true}));
    let was_a = s.model.wall(a).cloned();
    let out = run(&mut s, "copy", json!({"ids": [b], "by": [0, 6000]}));
    assert_eq!(ids(&out).len(), 2, "the wall and its Align lock: {out}");
    let out = run(&mut s, "copy", json!({"ids": [b], "by": [800, 0]}));
    assert_eq!((out["dropped"].clone(), ids(&out).len()), (json!(1), 1), "{out}");
    assert_eq!(s.model.wall(a).cloned(), was_a);
}

#[test]
fn a_lock_a_copy_can_no_longer_keep_is_dropped_rather_than_refusing_the_copy() {
    let mut s = Session::new();
    let a = wall(&mut s, [0.0, 0.0], [0.0, 4000.0]);
    let b = wall(&mut s, [2000.0, 0.0], [2000.0, 4000.0]);
    // A linear dimension measures across the page whichever way what it measures runs.
    let d = id_of(&run(
        &mut s,
        "dimension",
        json!({"refs": [{"id": a}, {"id": b}], "at": [1000, -1000], "kind": "linear", "orient": "horizontal"}),
    ));
    run(&mut s, "dimension_constraint", json!({"id": d, "locked": [0]}));
    let was: Vec<_> = [a, b].iter().map(|id| s.model.wall(*id).cloned()).collect();
    let out = run(&mut s, "rotate", json!({"ids": [a, b], "about": [10000, 0], "angle": 30, "copy": true}));
    assert_eq!((out["dropped"].clone(), ids(&out).len()), (json!(1), 2), "{out}");
    assert_eq!([a, b].iter().map(|id| s.model.wall(*id).cloned()).collect::<Vec<_>>(), was);
}

#[test]
fn a_paste_brings_the_locks_and_the_tags_of_what_was_copied_and_never_moves_an_original() {
    let mut s = Session::new();
    let (a, b, _) = locked_pair(&mut s);
    let door = id_of(&run(&mut s, "door", json!({"at": [0, 2000]})));
    run(&mut s, "tag", json!({"ids": [door]}));
    let was = |s: &Session| [a, b].map(|id| s.model.wall(id).cloned());
    let before = was(&s);
    // Both walls: the lock between them, and the tag of the door in the first.
    let copied = run(&mut s, "copy_to_clipboard", json!({"ids": [a, b], "view": 100000}));
    assert_eq!(copied["count"], 3, "what comes along unselected isn't counted: {copied}");
    let out = run(&mut s, "paste", json!({"view": 100000, "by": [9000, 0]}));
    let made = ids(&out);
    assert!(made.len() == 5 && out.get("dropped").is_none() && out["left_out"] == json!([]), "{out}");
    let copies: Vec<Guid> = made.iter().map(|id| guid(&s, *id)).collect();
    let of_copy = |d: &crate::model::Dimension| d.locked.len() == 1 && d.refs.iter().all(|r| copies.contains(&r.id));
    assert_eq!(dimensions(&s).iter().filter(|d| of_copy(d)).count(), 1);
    let Some(Element::Tag(t)) = s.model.elements.get(one_of(&s, &made, "tag")) else { panic!() };
    assert_eq!(t.host, guid(&s, one_of(&s, &made, "door")));
    // Onto another level: into that level's plan.
    let out = run(&mut s, "paste", json!({"mode": "levels", "levels": ["Level 2"]}));
    let Some(Element::Dimension(d)) = s.model.elements.get(one_of(&s, &ids(&out), "dimension")) else { panic!("{out}") };
    assert_eq!((d.level, d.view, d.locked.len()), (guid(&s, 100001), None, 1));
    // One wall alone: its lock to the other holds along the wall, and is dropped across it.
    run(&mut s, "copy_to_clipboard", json!({"ids": [b], "view": 100000}));
    let out = run(&mut s, "paste", json!({"view": 100000, "by": [0, 7000]}));
    assert!(ids(&out).len() == 2 && out.get("dropped").is_none(), "{out}");
    let out = run(&mut s, "paste", json!({"view": 100000, "by": [600, -9000]}));
    assert_eq!((ids(&out).len(), out["dropped"].clone()), (1, json!(1)), "{out}");
    assert_eq!(was(&s), before, "no original moved");
}

#[test]
fn a_paste_into_another_project_brings_the_lock_among_the_copies_and_drops_one_to_what_stayed_behind() {
    let mut s = Session::new();
    let (a, b, _) = locked_pair(&mut s);
    let text = |s: &mut Session, take: &[Id]| run(s, "copy_to_clipboard", json!({"ids": take, "view": 100000}))["clipboard"].clone();
    let (both, one) = (text(&mut s, &[a, b]), text(&mut s, &[a]));
    let mut other = Session::new();
    let out = run(&mut other, "paste", json!({"clipboard": both, "view": 100000, "by": [0, 0]}));
    assert!(ids(&out).len() == 3 && out.get("dropped").is_none(), "{out}");
    let out = run(&mut other, "paste", json!({"clipboard": one, "view": 100000, "by": [0, 9000]}));
    assert_eq!((ids(&out).len(), out["dropped"].clone()), (1, json!(1)), "{out}");
}

#[test]
fn a_spot_in_a_plan_comes_along_with_its_floors_copy_and_one_in_a_section_stays() {
    for way in WAYS {
        let mut s = Session::new();
        let fl = id_of(&run(&mut s, "floor", json!({"boundary": rect(0.0, 0.0, 4000.0, 4000.0)})));
        let section = id_of(&run(&mut s, "section", json!({"start": [-1000, 2000], "end": [5000, 2000]})));
        run(&mut s, "spot", json!({"at": [1000, 1000], "host": fl}));
        run(&mut s, "spot", json!({"at": [2000, 0], "view": section, "host": fl}));
        let made = copied(&mut s, way, &[fl], [10000.0, 0.0]);
        let Some(Element::Spot(sp)) = s.model.elements.get(one_of(&s, &made, "spot")) else { panic!() };
        assert_eq!((sp.at, sp.host), (crate::geom::P2(11000.0, 1000.0), Some(guid(&s, one_of(&s, &made, "floor")))), "{way:?}");
    }
}

#[test]
fn a_tag_on_a_door_comes_along_with_its_walls_copy_unselected() {
    let mut s = Session::new();
    let w = wall(&mut s, [0.0, 0.0], [6000.0, 0.0]);
    let door = id_of(&run(&mut s, "door", json!({"at": [2000, 0]})));
    let tag = id_of(&run(&mut s, "tag", json!({"ids": [door]})));
    let out = run(&mut s, "copy", json!({"ids": [w], "by": [0, 5000]}));
    let made = ids(&out);
    let (cd, ct) = (one_of(&s, &made, "door"), one_of(&s, &made, "tag"));
    let Some(Element::Tag(t)) = s.model.elements.get(ct) else { panic!() };
    assert_eq!(t.host, guid(&s, cd));
    let Some(Element::Tag(orig)) = s.model.elements.get(tag) else { panic!() };
    assert_eq!(t.offset, orig.offset, "its head where the original's is from its door");
}

#[test]
fn each_repeat_of_a_multiple_copy_copies_the_last_copies_with_their_lock() {
    // Multiple copies the last copies: each repeat takes the previous copies, the lock among them coming along.
    let mut s = Session::new();
    let (a, b, _) = locked_pair(&mut s);
    let mut last = vec![a, b];
    for k in 1..=3 {
        let out = run(&mut s, "copy", json!({"ids": last, "by": [0, 5000]}));
        let made = ids(&out);
        assert_eq!(made.len(), 3, "repeat {k}: {out}");
        last = made.into_iter().filter(|id| s.model.wall(*id).is_some()).collect();
        let ys: Vec<f64> = last.iter().filter_map(|id| s.model.wall(*id)).map(|w| w.start.1).collect();
        assert!(ys.iter().all(|y| (y - 5000.0 * k as f64).abs() < 1e-6), "measured from the last copy: {ys:?}");
    }
    assert_eq!(dimensions(&s).iter().filter(|d| d.locked.len() == 1).count(), 4);
}

// The family's and the adaptive modeller's copies follow the same rules.

mod family {
    use std::collections::BTreeMap;

    use crate::engine::Session;
    use crate::family::constraints::{Copying, DimRef, Edit, Moving};
    use crate::family_constraint_tests::{BAR, LEFT, RIGHT, g, run, the_box};

    fn boxed() -> Session {
        let mut s = Session::new();
        run(&mut s, "family", the_box());
        s
    }

    #[test]
    fn a_lock_to_a_plane_not_copied_comes_along_where_the_move_keeps_it_and_the_plane_never_follows() {
        let s = boxed();
        let f = &s.model.families["Box"];
        let bar = f.forms.iter().position(|x| x.guid == g(BAR)).unwrap();
        let v = f.values("Small", &BTreeMap::new()).unwrap();
        let take = Copying { forms: vec![bar], ..Copying::default() };
        // Along y, square to Left and Right: the bar's Align locks to them still hold, and come along naming them.
        let (c, dropped) = f.copies_by(&take, &v, [0.0, 2000.0, 0.0]).unwrap();
        assert_eq!(dropped, 0);
        let locks: Vec<_> = c.dimensions.iter().filter(|d| d.alignment).collect();
        assert_eq!(locks.len(), 2, "{:?}", c.dimensions);
        assert!(locks.iter().all(|d| d.refs.iter().any(|r| *r == DimRef::Plane(g(LEFT)) || *r == DimRef::Plane(g(RIGHT)))));
        // Added and moved, the copy keeps them, and Left and Right stay where they are.
        let mut with = f.clone();
        let n = with.forms.len();
        with.forms.extend(c.forms.iter().cloned());
        with.dimensions.extend(c.dimensions.iter().cloned());
        let moving = Moving { forms: vec![n], ..Moving::default() };
        let edits = with.move_by(&v, &moving, [0.0, 2000.0, 0.0]).unwrap();
        // What Left and Right are told: as where the copy moves with no lock to them.
        let mut free = with.clone();
        free.dimensions.truncate(f.dimensions.len());
        let alone = free.move_by(&v, &moving, [0.0, 2000.0, 0.0]).unwrap();
        let planes = |edits: &[Edit]| -> Vec<Edit> {
            edits
                .iter()
                .filter(|e| matches!(e, Edit::Plane(p, _) | Edit::PlaneTurn(p, _) if *p == g(LEFT) || *p == g(RIGHT)))
                .cloned()
                .collect()
        };
        assert_eq!(planes(&edits), planes(&alone), "Left and Right stay where they are");
        // Along x: they would pull Left and Right after the copy; dropped, and counted.
        let (c, dropped) = f.copies_by(&take, &v, [300.0, 0.0, 0.0]).unwrap();
        assert_eq!(dropped, 2);
        assert!(c.dimensions.iter().all(|d| !d.alignment), "{:?}", c.dimensions);
        // In place, what `copies` gives: nothing to what isn't copied.
        assert!(f.copies(&take).unwrap().dimensions.is_empty());
    }

    #[test]
    fn a_labelled_dimension_to_a_plane_not_copied_keeps_its_label_only_where_its_length_stays() {
        let s = boxed();
        let f = &s.model.families["Box"];
        // Left copied without Right: the label holds the length between them.
        let label = f.dimensions.iter().find(|d| d.label.as_deref() == Some("Width")).expect("the box is as wide as its Width").clone();
        assert!(label.refs.contains(&DimRef::Plane(g(LEFT))) && label.refs.contains(&DimRef::Plane(g(RIGHT))));
        for kv in ["Small", "Large"] {
            let v = f.values(kv, &BTreeMap::new()).unwrap();
            let take = |dimensions| Copying { planes: vec![g(LEFT)], dimensions, ..Copying::default() };
            let named =
                |c: &crate::family::constraints::Copies| c.dimensions.iter().filter(|d| d.label.as_deref() == Some("Width")).count();
            // Up along itself, Left's copy is as far from Right.
            let (c, _) = f.copies_by(&take(vec![]), &v, [0.0, 0.0, 700.0]).unwrap();
            assert_eq!(named(&c), 1, "{kv}: {:?}", c.dimensions);
            // Away from Right it isn't: the constraint is dropped; the dimension selected is copied, measuring alone.
            let (c, dropped) = f.copies_by(&take(vec![]), &v, [-50.0, 0.0, 0.0]).unwrap();
            assert!(named(&c) == 0 && dropped >= 1, "{kv}: {dropped} {:?}", c.dimensions);
            let (c, _) = f.copies_by(&take(vec![label.guid]), &v, [-50.0, 0.0, 0.0]).unwrap();
            let copy = c.dimensions.iter().find(|d| c.selected.contains(&d.guid)).expect("copied");
            assert!(
                copy.label.is_none() && copy.locked.is_empty() && !copy.equal && copy.refs.contains(&DimRef::Plane(g(RIGHT))),
                "{copy:?}"
            );
        }
    }

    #[test]
    fn a_plane_copied_along_itself_keeps_no_more_constraints_than_it_can_be_held_by() {
        // Left is held by Width to Right and by EQ about the centre: its copy can take one of them, not both.
        let s = boxed();
        let f = &s.model.families["Box"];
        for kv in ["Small", "Large"] {
            let v = f.values(kv, &BTreeMap::new()).unwrap();
            for by in [[0.0, 0.0, 700.0], [0.0, 0.0, 0.0]] {
                let (c, dropped) = f.copies_by(&Copying { planes: vec![g(LEFT)], ..Copying::default() }, &v, by).unwrap();
                assert_eq!(c.dimensions.len(), c.dimensions_of.len());
                assert!(c.dimensions.iter().any(|d| d.label.as_deref() == Some("Width")), "{:?}", c.dimensions);
                assert!(dropped >= 1 && c.dimensions.iter().all(|d| !d.equal), "{dropped} {:?}", c.dimensions);
                let mut with = f.clone();
                with.planes.extend(c.planes.iter().cloned());
                with.dimensions.extend(c.dimensions.iter().cloned());
                for t in f.types.keys() {
                    assert!(with.solve(&f.values(t, &BTreeMap::new()).unwrap()).is_ok(), "{t} is solved with the copy in it");
                }
                let moving = Moving { planes: vec![c.planes[0].guid], ..Moving::default() };
                with.move_by(&v, &moving, by).unwrap();
            }
        }
    }

    #[test]
    fn copying_a_plane_brings_what_is_drawn_on_it_only_where_that_is_selected_too() {
        let s = boxed();
        let f = &s.model.families["Box"];
        let c = f.copies(&Copying { planes: vec![g(LEFT)], ..Copying::default() }).unwrap();
        assert_eq!(c.planes.len(), 1);
        assert!(c.forms.is_empty() && c.lines.is_empty() && c.model_lines.is_empty() && c.nested.is_empty(), "{c:?}");
    }
}

mod adaptive {
    use std::collections::BTreeMap;

    use crate::adaptive::{Definition, Host, Operation};
    use crate::view3d::P3;

    fn near(a: P3, b: P3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
    }

    /// Two points, a line through them, a point on the line a quarter along it.
    fn a_line_and_a_point_on_it() -> (Definition, String, String) {
        let mut d = Definition::default();
        let a = d.add_point([0., 0., 0.]);
        let b = d.add_point([1000., 0., 0.]);
        let line = d.add_chain(&[a, b], false).unwrap();
        let on = d.add_hosted_point(&line, 0.25).unwrap();
        (d, line, on)
    }

    fn host_of(d: &Definition, id: &str) -> Option<Host> {
        match &d.nodes.iter().find(|n| n.id == id)?.operation {
            Operation::Point { host, .. } => Some(host.clone()),
            _ => None,
        }
    }

    #[test]
    fn a_copy_of_a_line_brings_the_points_on_it_onto_its_copy() {
        let (mut d, line, on) = a_line_and_a_point_on_it();
        let r = d.evaluate(&BTreeMap::new(), &d.preview);
        let made = d.copy_elements(std::slice::from_ref(&line), [0., 500., 0.], &r).unwrap();
        assert_eq!(made.len(), 4, "the line, its two points and the point on it: {made:?}");
        let after = d.evaluate(&BTreeMap::new(), &d.preview);
        let copy_on = made.iter().find(|id| matches!(host_of(&d, id), Some(Host::Curve { .. }))).unwrap();
        let Some(Host::Curve { curve, .. }) = host_of(&d, copy_on) else { panic!() };
        assert!(made.contains(&curve), "on the line's copy");
        assert!(near(after.origin(copy_on).unwrap(), [250., 500., 0.]));
        assert!(near(after.origin(&on).unwrap(), [250., 0., 0.]), "the original stays");
    }

    #[test]
    fn a_copy_of_a_point_on_a_line_not_copied_stays_on_it_where_it_goes_not_on_top_of_the_original() {
        let (mut d, line, on) = a_line_and_a_point_on_it();
        let r = d.evaluate(&BTreeMap::new(), &d.preview);
        let made = d.copy_elements(std::slice::from_ref(&on), [400., 0., 0.], &r).unwrap();
        assert_eq!(made.len(), 1);
        assert!(matches!(host_of(&d, &made[0]), Some(Host::Curve { curve, .. }) if curve == line), "still on the line");
        let after = d.evaluate(&BTreeMap::new(), &d.preview);
        // Where it lands is found on a fine run of places along the line (`move_point`): within a millimetre here.
        let at = after.origin(&made[0]).unwrap();
        assert!((at[0] - 650.).abs() < 1. && at[1].abs() < 1e-6 && at[2].abs() < 1e-6, "{at:?}");
        assert!(near(after.origin(&on).unwrap(), [250., 0., 0.]));
    }
}

/// A sign family placed on reference planes: a box 1000 by 1000, 100 thick, work plane-based.
fn sign(s: &mut Session) {
    run(
        s,
        "family",
        json!({"name": "Sign", "category": "generic", "types": {"A": {}},
               "options": {"work_plane_based": true},
               "forms": [{"profile": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]], "to": 100}]}),
    );
}

fn host_of(s: &Session, id: Id) -> Option<crate::hosting::HostRef> {
    match s.model.elements.get(id) {
        Some(Element::Component(c)) => c.host.map(|h| h.host),
        other => panic!("{other:?}"),
    }
}

/// Where a component's insertion point is in space.
fn placed(s: &Session, id: Id) -> [f64; 3] {
    let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!() };
    s.model.component_placement(c).insertion
}

#[test]
fn keep_host_on_a_copy_stays_on_its_reference_plane_and_off_it_goes_on_the_work_plane_or_its_level() {
    use crate::hosting::HostRef;
    for way in WAYS {
        let mut s = Session::new();
        sign(&mut s);
        let raised = id_of(&run(
            &mut s,
            "reference_plane",
            json!({"name": "Raised", "start": [0, 0, 500], "end": [10000, 0, 500], "up": [0, 1, 0]}),
        ));
        let other =
            id_of(&run(&mut s, "reference_plane", json!({"name": "Other", "start": [0, 0, 900], "end": [10000, 0, 900], "up": [0, 1, 0]})));
        let c = id_of(&run(&mut s, "component", json!({"family": "Sign", "at": [2000, 2000], "host": {"plane": "Raised"}})));
        let paste = |s: &mut Session, by: [f64; 2], extra: Value| {
            let mut p = json!({"view": 100000, "by": by});
            p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            match way {
                Way::Copy => {
                    let mut q = json!({"ids": [c], "by": by});
                    q.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
                    ids(&run(s, "copy", q))
                }
                Way::Paste => {
                    run(s, "copy_to_clipboard", json!({"ids": [c], "view": 100000}));
                    ids(&run(s, "paste", p))
                }
            }
        };
        // On: on the plane.
        let made = paste(&mut s, [3000.0, 0.0], json!({}));
        assert_eq!(host_of(&s, made[0]), Some(HostRef::Plane(guid(&s, raised))), "{way:?}");
        let was = placed(&s, c);
        let near = |a: [f64; 3], b: [f64; 3]| assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-6), "{way:?}: {a:?} {b:?}");
        near(placed(&s, made[0]), [was[0] + 3000.0, was[1], was[2]]);
        // Off, with a work plane: on that one, where it lands.
        let made = paste(&mut s, [6000.0, 0.0], json!({"keep_host": false, "work_plane": other}));
        assert_eq!(host_of(&s, made[0]), Some(HostRef::Plane(guid(&s, other))), "{way:?}");
        near(placed(&s, made[0]), [was[0] + 6000.0, was[1], was[2] + 400.0]);
        // Off, with none: on its level, where it was put.
        let made = paste(&mut s, [0.0, 4000.0], json!({"keep_host": false}));
        assert_eq!(host_of(&s, made[0]), None, "{way:?}");
        near(placed(&s, made[0]), [was[0], was[1] + 4000.0, was[2]]);
    }
}

#[test]
fn keep_host_off_leaves_a_door_in_its_wall_and_a_component_on_a_face_on_its_face() {
    for way in WAYS {
        let mut s = Session::new();
        let w = wall(&mut s, [0.0, 0.0], [6000.0, 0.0]);
        let door = id_of(&run(&mut s, "door", json!({"at": [2000, 0]})));
        let light = on_wall(&mut s, w, 4000.0);
        let made = match way {
            Way::Copy => ids(&run(&mut s, "copy", json!({"ids": [door, light], "by": [1500, 0], "keep_host": false}))),
            Way::Paste => {
                run(&mut s, "copy_to_clipboard", json!({"ids": [door, light], "view": 100000}));
                ids(&run(&mut s, "paste", json!({"view": 100000, "by": [1500, 0], "keep_host": false})))
            }
        };
        let (cd, cl) = (one_of(&s, &made, "door"), one_of(&s, &made, "component"));
        let Some(Element::Door(o)) = s.model.elements.get(cd) else { panic!() };
        assert_eq!(o.host, guid(&s, w), "{way:?}");
        assert_eq!(host_of(&s, cl).map(|h| h.guid()), Some(guid(&s, w)), "{way:?}: it stays on its face");
    }
}

mod keep_host_engines {
    use std::collections::BTreeMap;

    use crate::adaptive::{Definition, Host, Operation};
    use crate::engine::Session;
    use crate::family::PlaneRef;
    use crate::family::constraints::Copying;
    use crate::family_constraint_tests::{BAR, LEFT, g, run, the_box};

    #[test]
    fn adaptive_keep_host_off_puts_a_copy_on_a_line_not_copied_on_the_work_plane_where_it_lands() {
        let mut d = Definition::default();
        let a = d.add_point([0., 0., 0.]);
        let b = d.add_point([1000., 0., 0.]);
        let line = d.add_chain(&[a, b], false).unwrap();
        let on = d.add_hosted_point(&line, 0.25).unwrap();
        let wp = Some(PlaneRef::Plane(crate::family::REF_LEVEL));
        for keep in [true, false] {
            let r = d.evaluate(&BTreeMap::new(), &d.preview);
            let made = d.copy_elements_with(std::slice::from_ref(&on), [400., 0., 0.], &r, keep, wp).unwrap();
            let host = match &d.nodes.iter().find(|n| n.id == made[0]).unwrap().operation {
                Operation::Point { host, .. } => host.clone(),
                other => panic!("{other:?}"),
            };
            if keep {
                assert!(matches!(host, Host::Curve { .. }), "{host:?}");
            } else {
                assert!(matches!(host, Host::World { plane, .. } if plane == wp), "{host:?}");
            }
            let after = d.evaluate(&BTreeMap::new(), &d.preview);
            let at = after.origin(&made[0]).unwrap();
            assert!((at[0] - 650.).abs() < 1. && at[1].abs() < 1e-6, "{keep}: {at:?}");
        }
    }

    #[test]
    fn adaptive_keep_host_off_a_copy_dragged_off_the_line_goes_all_the_way_and_the_line_stays() {
        let mut d = Definition::default();
        let a = d.add_point([0., 0., 0.]);
        let b = d.add_point([1000., 0., 0.]);
        let line = d.add_chain(&[a, b], false).unwrap();
        let on = d.add_hosted_point(&line, 0.25).unwrap();
        let before = d.nodes.clone();
        let r = d.evaluate(&BTreeMap::new(), &d.preview);
        let made = d.copy_elements_with(std::slice::from_ref(&on), [100., 700., 50.], &r, false, None).unwrap();
        let after = d.evaluate(&BTreeMap::new(), &d.preview);
        let at = after.origin(&made[0]).unwrap();
        assert!((0..3).all(|k| (at[k] - [350., 700., 50.][k]).abs() < 1e-6), "{at:?}");
        assert_eq!(d.nodes[..before.len()], before[..], "the originals stay");
    }

    #[test]
    fn family_keep_host_off_puts_a_form_on_a_parallel_work_plane_where_it_stands() {
        let mut s = Session::new();
        run(&mut s, "family", the_box());
        let f = &s.model.families["Box"];
        let bar = f.forms.iter().position(|x| x.guid == g(BAR)).unwrap();
        // The bar is on Center (Left/Right); Left is parallel to it, 300 to its left at the Small type's width.
        let take = |wp| Copying { forms: vec![bar], work_plane: wp, ..Copying::default() };
        let on = f.copies(&take(None)).unwrap();
        assert_eq!(on.forms[0].host, f.forms[bar].host, "Keep Host on");
        let off = f.copies(&take(Some(PlaneRef::Plane(g(LEFT))))).unwrap();
        assert_eq!(off.forms[0].host, PlaneRef::Plane(g(LEFT)));
        // Where it stands, it is where the original is.
        let extent = |form: crate::family::Form| {
            let mut x = f.clone();
            x.dimensions.clear();
            x.forms = vec![form];
            let v = x.values("Small", &BTreeMap::new()).unwrap();
            let pts: Vec<[f64; 3]> = x.pieces(&v).unwrap().iter().flat_map(|p| p.tris.iter().flatten().copied()).collect();
            let lo: [f64; 3] = std::array::from_fn(|k| pts.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min));
            let hi: [f64; 3] = std::array::from_fn(|k| pts.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max));
            (lo, hi)
        };
        let (a, b) = (extent(f.forms[bar].clone()), extent(off.forms[0].clone()));
        assert!((0..3).all(|k| (a.0[k] - b.0[k]).abs() < 1e-6 && (a.1[k] - b.1[k]).abs() < 1e-6), "{a:?} {b:?}");
        // A plane square to it can't take it: it keeps its own.
        let front = Copying { forms: vec![bar], work_plane: Some(PlaneRef::Plane(crate::family::REF_LEVEL)), ..Copying::default() };
        assert_eq!(f.copies(&front).unwrap().forms[0].host, f.forms[bar].host);
    }
}

// Where the copies end up is what a carried lock is judged by, and what a relation carries is the elements it is of.

fn x_of(s: &Session, id: Id) -> f64 {
    s.model.wall(id).map_or(f64::NAN, |w| w.start.0)
}

/// Dimension of `refs` through `at`, its segments `locked`.
fn locked(s: &mut Session, refs: Value, at: [f64; 2], segments: Value) -> Id {
    let d = id_of(&run(s, "dimension", json!({"refs": refs, "at": at})));
    run(s, "dimension_constraint", json!({"id": d, "locked": segments}));
    d
}

/// The locked segments of dimension `id`, each by the elements it is between and its length.
fn locks_of(s: &Session, id: Id) -> Vec<(BTreeSet<Id>, f64)> {
    let Some(Element::Dimension(d)) = s.model.elements.get(id) else { panic!("no dimension {id}") };
    let (_, st) = s.model.stations(d);
    let at = |i: usize| s.model.elements.id(st[i].2.id).unwrap();
    d.locked.iter().map(|l| (BTreeSet::from([at(l.segment), at(l.segment + 1)]), l.length)).collect()
}

/// A copy of `ids` moved `by`, by Copy or by a paste by hand: the reply.
fn reply(s: &mut Session, way: Way, ids: &[Id], by: [f64; 2]) -> Value {
    match way {
        Way::Copy => run(s, "copy", json!({"ids": ids, "by": by})),
        Way::Paste => {
            run(s, "copy_to_clipboard", json!({"ids": ids, "view": 100000}));
            run(s, "paste", json!({"view": 100000, "by": by}))
        }
    }
}

#[test]
fn a_lock_on_a_component_is_judged_where_its_host_puts_the_copy_so_no_original_moves() {
    for way in WAYS {
        // On an upright reference plane running north-east, then on the face of a wall that does.
        for on_wall in [false, true] {
            let mut s = Session::new();
            sign(&mut s);
            let host = if on_wall {
                let w = wall(&mut s, [0.0, 0.0], [4000.0, 4000.0]);
                json!({"face": {"element": w, "face": "exterior"}})
            } else {
                run(&mut s, "reference_plane", json!({"name": "Skew", "start": [0, 0, 0], "end": [4000, 4000, 0], "up": [0, 0, 1]}));
                json!({"plane": "Skew"})
            };
            let c = id_of(&run(&mut s, "component", json!({"family": "Sign", "at": [1000, 1000, 500], "host": host, "angle": 0})));
            let w = wall(&mut s, [8000.0, -5000.0], [8000.0, 5000.0]);
            // An end of the component's line, where it is a point, measures whichever way its line runs.
            let d = id_of(&run(
                &mut s,
                "dimension",
                json!({"refs": [{"id": c, "face": "across", "point": "start"}, {"id": w}], "at": [2000, -3000], "kind": "linear", "orient": "horizontal"}),
            ));
            run(&mut s, "dimension_constraint", json!({"id": d, "locked": [0]}));
            let out = reply(&mut s, way, &[c], [0.0, 1000.0]);
            assert_eq!(x_of(&s, w), 8000.0, "{way:?} {on_wall}: the wall not copied stays: {out}");
            assert_eq!((out["dropped"].clone(), ids(&out).len()), (json!(1), 1), "{way:?} {on_wall}: {out}");
        }
    }
}

#[test]
fn a_lock_that_holds_once_the_copy_is_back_on_its_face_comes_along() {
    for way in WAYS {
        let mut s = Session::new();
        let host = wall(&mut s, [0.0, 0.0], [6000.0, 0.0]);
        let c = on_wall(&mut s, host, 2000.0);
        let far = wall(&mut s, [0.0, 5000.0], [6000.0, 5000.0]);
        let d = id_of(&run(
            &mut s,
            "dimension",
            json!({"refs": [{"id": c}, {"id": far}], "at": [-1000, 2000], "kind": "linear", "orient": "vertical"}),
        ));
        run(&mut s, "dimension_constraint", json!({"id": d, "locked": [0]}));
        // Off the face by 200: its host takes it back onto it, as far from the other wall as the original.
        let out = reply(&mut s, way, &[c], [500.0, 200.0]);
        assert!(out.get("dropped").is_none() && ids(&out).len() == 2, "{way:?}: {out}");
        assert_eq!(locks_of(&s, one_of(&s, &ids(&out), "dimension")).len(), 1);
        assert_eq!(s.model.wall(far).map(|w| w.start.1), Some(5000.0));
    }
}

#[test]
fn a_lock_on_a_wall_in_a_curtain_walls_cell_is_judged_where_the_cell_is() {
    for way in WAYS {
        let mut s = Session::new();
        run(
            &mut s,
            "type",
            json!({"category": "wall", "name": "Grid", "curtain": {"columns": {"segments": [2000.0]}, "rows": {"segments": [3000.0]}}}),
        );
        let cw = id_of(&run(&mut s, "wall", json!({"points": [[0, 0], [0, 4000]], "type": "Grid", "height": 3000})));
        let cell = id_of(&run(&mut s, "curtain_panel_wall", json!({"wall": cw, "column": 0, "row": 0})));
        let w = wall(&mut s, [5000.0, 0.0], [5000.0, 4000.0]);
        locked(&mut s, json!([{"id": cell}, {"id": w}]), [2000.0, 500.0], json!([0]));
        let out = reply(&mut s, way, &[cw], [700.0, 0.0]);
        assert_eq!((x_of(&s, w), out["dropped"].clone()), (5000.0, json!(1)), "{way:?}: {out}");
    }
}

/// A wall and a column on Level 1 under a floor of Level 2, their tops attached to it.
fn under_a_floor(s: &mut Session) -> (Id, Id, Id) {
    let fl = id_of(&run(s, "floor", json!({"boundary": rect(-1000.0, -1000.0, 8000.0, 8000.0), "level": "Level 2"})));
    let w = wall(s, [0.0, 0.0], [5000.0, 0.0]);
    let c = id_of(&run(s, "column", json!({"at": [2000, 2000]})));
    for id in [w, c] {
        run(s, "modify", json!({"id": id, "attach_top": fl}));
    }
    (fl, w, c)
}

fn attached_top(s: &Session, id: Id) -> Option<Guid> {
    match s.model.elements.get(id) {
        Some(Element::Wall(w)) => w.attach_top,
        Some(e) => e.column().and_then(|c| c.attach_top),
        None => None,
    }
}

#[test]
fn a_wall_pasted_over_the_floor_its_top_is_attached_to_lets_go_of_it() {
    let mut s = Session::new();
    let (fl, w, c) = under_a_floor(&mut s);
    run(&mut s, "copy_to_clipboard", json!({"ids": [w, c], "view": 100000}));
    for p in [json!({"mode": "levels", "levels": ["Level 2"]}), json!({"view": 100001, "by": [0, 0]})] {
        let out = run(&mut s, "paste", p);
        let made = ids(&out);
        assert_eq!(made.len(), 2, "{out}");
        for id in &made {
            assert_eq!(attached_top(&s, *id), None, "the floor is under it: {out}");
        }
        let cw = one_of(&s, &made, "wall");
        let cw = s.model.wall(cw).unwrap();
        assert_eq!(s.model.base_z(cw), s.model.elevation(100001));
        // On its own level it keeps it.
        run(&mut s, "delete", json!({"ids": made}));
    }
    let made = ids(&run(&mut s, "paste", json!({"view": 100000, "by": [500, 500]})));
    assert!(made.iter().all(|id| attached_top(&s, *id) == Some(guid(&s, fl))));
}

#[test]
fn an_attachment_to_a_roof_over_both_levels_stays_and_one_that_would_run_through_a_storey_goes() {
    let mut s = Session::new();
    let roof = id_of(&run(
        &mut s,
        "roof",
        json!({"boundary": rect(-1000.0, -1000.0, 8000.0, 8000.0), "slope": 0, "level": "Level 2", "offset": 3000}),
    ));
    let c = id_of(&run(&mut s, "column", json!({"at": [2000, 2000]})));
    run(&mut s, "modify", json!({"id": c, "attach_top": roof}));
    run(&mut s, "copy_to_clipboard", json!({"ids": [c], "view": 100000}));
    let up = ids(&run(&mut s, "paste", json!({"mode": "levels", "levels": ["Level 2"]})));
    assert_eq!(attached_top(&s, up[0]), Some(guid(&s, roof)), "the roof is over it there too");
    let off = ids(&run(&mut s, "paste", json!({"view": 100001, "by": [20000, 0]})));
    assert_eq!(attached_top(&s, off[0]), None, "clear of the roof");
    // Down a storey it would stand twice as tall: as tall as its own top constraint makes it instead.
    run(&mut s, "copy_to_clipboard", json!({"ids": [up[0]], "view": 100001}));
    let down = ids(&run(&mut s, "paste", json!({"view": 100000, "by": [1000, 0]})));
    assert_eq!(attached_top(&s, down[0]), None);
}

#[test]
fn a_component_on_a_wall_is_pasted_on_another_level_only_where_the_wall_reaches() {
    for (height, stays) in [(3000.0, false), (6000.0, true)] {
        let mut s = Session::new();
        let w = id_of(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": height})));
        let c = on_wall(&mut s, w, 2000.0);
        let note = id_of(&run(&mut s, "column", json!({"at": [2000, 3000]})));
        run(&mut s, "copy_to_clipboard", json!({"ids": [c, note], "view": 100000}));
        let out = run(&mut s, "paste", json!({"mode": "levels", "levels": ["Level 2"]}));
        let on: Vec<Id> = ids(&out).into_iter().filter(|id| matches!(s.model.elements.get(*id), Some(Element::Component(_)))).collect();
        assert_eq!(on.len(), usize::from(stays), "{height}: {out}");
        assert_eq!(out["left_out"].as_array().map_or(0, Vec::len), usize::from(!stays), "{height}: {out}");
        if let [one] = on.as_slice() {
            assert_eq!(placed(&s, *one)[2], placed(&s, c)[2] + s.model.elevation(100001), "on the wall, a level up");
        }
    }
}

#[test]
fn a_room_pasted_on_another_level_isnt_connected_to_the_floor_it_left() {
    let mut s = Session::new();
    run(&mut s, "type", json!({"category": "room", "name": "Finished", "floor": "Generic - 200mm", "floor_offset": 50}));
    run(&mut s, "wall", json!({"points": rect(0.0, 0.0, 4000.0, 3000.0), "closed": true, "height": 6000}));
    let room = id_of(&run(&mut s, "room", json!({"point": [2000, 1500], "type": "Finished"})));
    let Some(Element::Room(r)) = s.model.elements.get(room) else { panic!() };
    let first = r.floor;
    assert!(matches!(first, Finish::Connected(_)));
    run(&mut s, "copy_to_clipboard", json!({"ids": [room], "view": 100000}));
    let out = run(&mut s, "paste", json!({"mode": "levels", "levels": ["Level 2"]}));
    let Some(Element::Room(r)) = s.model.elements.get(one_of(&s, &ids(&out), "room")) else { panic!() };
    assert_ne!(r.floor, first, "{out}");
}

fn tags(s: &Session, made: &[Id]) -> Vec<crate::model::Tag> {
    made.iter()
        .filter_map(|id| match s.model.elements.get(*id) {
            Some(Element::Tag(t)) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

/// A wall with a door tagged in Level 1's plan and in a second plan view of it.
fn tagged_twice(s: &mut Session) -> (Id, Guid) {
    let w = wall(s, [0.0, 0.0], [6000.0, 0.0]);
    let door = id_of(&run(s, "door", json!({"at": [2000, 0]})));
    let second = id_of(&run(s, "duplicate_view", json!({"view": 100000})));
    run(s, "tag", json!({"ids": [door]}));
    run(s, "tag", json!({"ids": [door], "level": second}));
    let g = guid(s, second);
    (w, g)
}

#[test]
fn carried_tags_keep_their_own_views_on_their_level_by_copy_and_by_paste() {
    for way in WAYS {
        let mut s = Session::new();
        let (w, second) = tagged_twice(&mut s);
        let made = copied(&mut s, way, &[w], [0.0, 5000.0]);
        let views: BTreeSet<Option<Guid>> = tags(&s, &made).into_iter().map(|t| t.view).collect();
        assert_eq!((views, tags(&s, &made).len()), (BTreeSet::from([None, Some(second)]), 2), "{way:?}");
    }
    // Cut and pasted back: the second view still has its tag.
    let mut s = Session::new();
    let (w, second) = tagged_twice(&mut s);
    run(&mut s, "cut_to_clipboard", json!({"ids": [w], "view": 100000}));
    let made = ids(&run(&mut s, "paste", json!({"view": 100000, "by": [0, 5000]})));
    assert_eq!(tags(&s, &made).iter().filter(|t| t.view == Some(second)).count(), 1);
}

#[test]
fn carried_tags_go_to_another_level_or_project_from_one_view_only() {
    let mut s = Session::new();
    let (w, _) = tagged_twice(&mut s);
    let text = run(&mut s, "copy_to_clipboard", json!({"ids": [w], "view": 100000}))["clipboard"].clone();
    let made = ids(&run(&mut s, "paste", json!({"mode": "levels", "levels": ["Level 2"]})));
    assert_eq!(tags(&s, &made).len(), 1, "one tag, not two on top of each other");
    let mut other = Session::new();
    let made = ids(&run(&mut other, "paste", json!({"clipboard": text, "view": 100000, "by": [0, 0]})));
    assert_eq!(tags(&other, &made).len(), 1);
}

#[test]
fn a_tag_pasted_without_its_host_goes_where_it_is_put_and_not_into_another_levels_plan() {
    let mut s = Session::new();
    wall(&mut s, [0.0, 0.0], [6000.0, 0.0]);
    let door = id_of(&run(&mut s, "door", json!({"at": [2000, 0]})));
    let tag = id_of(&run(&mut s, "tag", json!({"ids": [door]})));
    let note = id_of(&run(&mut s, "text", json!({"text": "A", "at": [100, 100], "view": 100000})));
    let was = tags(&s, &[tag])[0].clone();
    run(&mut s, "copy_to_clipboard", json!({"ids": [tag], "view": 100000}));
    let made = ids(&run(&mut s, "paste", json!({"view": 100000, "by": [2000, 300]})));
    let t = tags(&s, &made)[0].clone();
    assert_eq!((t.host, t.offset), (was.host, was.offset + crate::geom::P2(2000.0, 300.0)));
    // Into a plan view of another level, beside a note: the note goes, the tag is left out, saying why.
    let up = id_of(&run(&mut s, "duplicate_view", json!({"view": 100001})));
    run(&mut s, "copy_to_clipboard", json!({"ids": [tag, note], "view": 100000}));
    for view in [up, 100001] {
        let out = run(&mut s, "paste", json!({"view": view, "by": [0, 0]}));
        assert_eq!((ids(&out).len(), out["left_out"].as_array().map_or(0, Vec::len)), (1, 1), "{out}");
    }
}

/// Walls running north at `xs`, and one string of dimensions along them, its segments `segments` locked.
fn string(s: &mut Session, xs: &[f64], segments: Value) -> (Vec<Id>, Id) {
    let walls: Vec<Id> = xs.iter().map(|x| wall(s, [*x, 0.0], [*x, 4000.0])).collect();
    let refs: Vec<Value> = walls.iter().map(|w| json!({"id": w})).collect();
    let d = locked(s, json!(refs), [500.0, -1000.0], segments);
    (walls, d)
}

#[test]
fn a_lock_between_two_originals_doesnt_come_along_with_what_only_shares_its_string() {
    for way in WAYS {
        let mut s = Session::new();
        let (w, _) = string(&mut s, &[0.0, 1000.0, 3000.0], json!([1]));
        for by in [[0.0, 6000.0], [-500.0, 0.0], [5000.0, 0.0]] {
            let out = reply(&mut s, way, &[w[0]], by);
            assert!(ids(&out).len() == 1 && out.get("dropped").is_none(), "{way:?}: {out}");
        }
    }
    // With a lock of its own the string comes, holding that one only.
    for way in WAYS {
        let mut s = Session::new();
        let (w, d) = string(&mut s, &[0.0, 1000.0, 3000.0, 6000.0], json!([0, 2]));
        let out = reply(&mut s, way, &[w[0]], [0.0, 6000.0]);
        let made = ids(&out);
        let cd = one_of(&s, &made, "dimension");
        assert_eq!(locks_of(&s, cd), vec![(BTreeSet::from([one_of(&s, &made, "wall"), w[1]]), 1000.0)], "{way:?}: {out}");
        assert_eq!(locks_of(&s, d).len(), 2, "the original's stay");
    }
}

#[test]
fn a_lock_among_the_copies_stays_where_another_of_its_string_no_longer_holds() {
    for way in WAYS {
        let mut s = Session::new();
        let (w, _) = string(&mut s, &[0.0, 1000.0, 3000.0], json!([0, 1]));
        let out = reply(&mut s, way, &[w[0], w[1]], [500.0, 6000.0]);
        assert_eq!(out["dropped"], 1, "{way:?}: {out}");
        let made = ids(&out);
        let walls: BTreeSet<Id> = made.iter().copied().filter(|id| s.model.wall(*id).is_some()).collect();
        assert_eq!(locks_of(&s, one_of(&s, &made, "dimension")), vec![(walls, 1000.0)], "{way:?}");
        assert_eq!(w.iter().map(|id| x_of(&s, *id)).collect::<Vec<_>>(), [0.0, 1000.0, 3000.0]);
    }
}

#[test]
fn a_mirrored_or_turned_copy_keeps_its_locks_and_texts_on_the_same_two_walls() {
    for (xs, other) in [([0.0, 1000.0, 3000.0], 2000.0), ([0.0, 1000.0, 2000.0], 1000.0)] {
        for (c, p) in [
            ("mirror", json!({"axis": [[10000, 0], [10000, 1000]], "copy": true})),
            ("rotate", json!({"about": [10000, 0], "angle": 180, "copy": true})),
        ] {
            let mut s = Session::new();
            let (w, d) = string(&mut s, &xs, json!([0]));
            if let Some(Element::Dimension(d)) = s.model_mut().elements.get_mut(d) {
                d.texts = vec![crate::model::SegmentText { segment: 0, below: "clear".into(), ..Default::default() }];
            }
            let mut p = p.clone();
            p["ids"] = json!(w);
            let out = run(&mut s, c, p);
            assert!(out.get("dropped").is_none(), "{c}: {out}");
            let made = ids(&out);
            // The first two walls' copies are the two easternmost.
            let mut walls: Vec<Id> = made.iter().copied().filter(|id| s.model.wall(*id).is_some()).collect();
            walls.sort_by(|a, b| x_of(&s, *a).total_cmp(&x_of(&s, *b)));
            assert!((x_of(&s, walls[1]) - x_of(&s, walls[0]) - other).abs() < 1e-6);
            let cd = one_of(&s, &made, "dimension");
            assert_eq!(locks_of(&s, cd), vec![(BTreeSet::from([walls[1], walls[2]]), 1000.0)], "{c}");
            let Some(Element::Dimension(copy)) = s.model.elements.get(cd) else { panic!() };
            assert_eq!(copy.texts.iter().map(|t| t.segment).collect::<Vec<_>>(), [1], "{c}");
        }
    }
}

#[test]
fn a_copy_straight_up_puts_no_second_tag_or_dimension_over_the_first() {
    let mut s = Session::new();
    let (a, b, _) = locked_pair(&mut s);
    let door = id_of(&run(&mut s, "door", json!({"at": [0, 2000]})));
    run(&mut s, "tag", json!({"ids": [door]}));
    // Their tops stay at the level over them.
    let out = run(&mut s, "copy", json!({"ids": [a, b], "by": [0, 0, 1000]}));
    let made = ids(&out);
    assert!(made.iter().all(|id| !matches!(s.model.elements.get(*id), Some(Element::Tag(_) | Element::Dimension(_)))), "{out}");
    assert!(made.len() == 3 && out.get("dropped").is_none(), "{out}");
    // Moved in plan too, they come.
    let out = run(&mut s, "copy", json!({"ids": [a, b], "by": [0, 9000, 1000]}));
    assert_eq!(ids(&out).len(), 5, "{out}");
}

#[test]
fn a_family_string_brings_only_the_locks_of_what_is_copied() {
    use crate::family::constraints::Copying;
    use crate::family_constraint_tests::{LEFT, RIGHT, g, the_box};
    let mut s = Session::new();
    let mut p = the_box();
    // One string from Left over Center and Right to a plane further right, only its last segment locked.
    let far = "11111111-1111-4111-8111-000000000009";
    p["ref_planes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"guid": far, "name": "Far", "start": [900.0, -1000.0, 0.0], "end": [900.0, 1000.0, 0.0], "up": [0.0, 0.0, 1.0]}));
    p["dimensions"].as_array_mut().unwrap().push(
        json!({"view": "plan", "refs": [{"plane": LEFT}, {"plane": RIGHT}, {"plane": far}], "at": [0, -1200, 0], "locked": [{"segment": 1, "length": 400}]}),
    );
    run(&mut s, "family", p);
    let f = &s.model.families["Box"];
    let v = f.values("Small", &std::collections::BTreeMap::new()).unwrap();
    let strings = |planes: Vec<Guid>, by: [f64; 3]| {
        let (c, _) = f.copies_by(&Copying { planes, ..Copying::default() }, &v, by).unwrap();
        c.dimensions.iter().filter(|d| d.refs.len() == 3 && d.locked.len() == 1).count()
    };
    assert_eq!(strings(vec![g(LEFT)], [0.0, 0.0, 700.0]), 0, "the lock is between two planes not copied");
    assert_eq!(strings(vec![g(far)], [0.0, 0.0, 700.0]), 1);
}

mod on_a_form {
    use std::collections::BTreeMap;

    use crate::adaptive::{Definition, Evaluated, Host, Mesh, Operation, Transform};
    use crate::family::Expr;
    use crate::view3d::P3;

    /// A box 1000 by 800 by 200, its mesh and its id.
    fn block() -> (Definition, Mesh, String) {
        let mut d = Definition::default();
        let p: Vec<String> = [[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.], [0., 800., 0.]].map(|at| d.add_point(at)).to_vec();
        let profile = d.add_chain(&p, true).unwrap();
        let form = d.create_form(&[profile], 200., false).unwrap();
        let r = d.evaluate(&BTreeMap::new(), &d.preview);
        let Some(Evaluated::Form { mesh, .. }) = r.values.get(&form) else { panic!("{:?}", r.diagnostics) };
        let mesh = mesh.clone();
        (d, mesh, form)
    }

    fn hosted(d: &mut Definition, host: Host) -> String {
        let id = d.add_point([0.; 3]);
        d.nodes.iter_mut().find(|n| n.id == id).unwrap().operation = Operation::Point { host, transform: Transform::default() };
        id
    }

    fn at(d: &Definition, id: &str) -> P3 {
        let r = d.evaluate(&BTreeMap::new(), &d.preview);
        r.origin(id).unwrap_or_else(|| panic!("{:?}", r.diagnostics))
    }

    fn host(d: &Definition, id: &str) -> Host {
        match &d.nodes.iter().find(|n| n.id == id).unwrap().operation {
            Operation::Point { host, .. } => host.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn near(a: P3, b: P3) {
        assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-6), "{a:?} != {b:?}");
    }

    fn copy(d: &mut Definition, id: &String, by: P3, keep: bool) -> Result<Vec<String>, String> {
        let r = d.evaluate(&BTreeMap::new(), &d.preview);
        d.copy_elements_with(std::slice::from_ref(id), by, &r, keep, None)
    }

    #[test]
    fn a_copy_of_a_point_on_a_face_goes_over_the_face_and_stops_at_its_edge() {
        for keep in [true, false] {
            let (mut d, mesh, form) = block();
            // On a triangle of the top, 200 or more from the middle of the other.
            let face = mesh.faces.iter().position(|f| f.iter().all(|v| mesh.vertices[*v][2] > 199.)).unwrap();
            let third = || Expr::Number(1. / 3.);
            let on = hosted(
                &mut d,
                Host::Face { form: form.clone(), topology: mesh.topology(), face, barycentric: [third(), third(), third()] },
            );
            let from = at(&d, &on);
            // Across the diagonal the top is split by, onto its other half.
            let to = [1000. - from[0], 800. - from[1], 200.];
            let made = copy(&mut d, &on, [to[0] - from[0], to[1] - from[1], 0.], keep).unwrap();
            near(at(&d, &made[0]), to);
            assert!(matches!(host(&d, &made[0]), Host::Face { form: f, .. } if f == form), "still on the form");
            near(at(&d, &on), from);
            // Past the edge: at the edge, not down the side.
            let made = copy(&mut d, &on, [5000., 0., -50.], keep).unwrap();
            near(at(&d, &made[0]), [1000., from[1], 200.]);
            // Square off the face it would land on the original: no hidden second point.
            let nodes = d.nodes.len();
            assert!(copy(&mut d, &on, [0., 0., 500.], keep).is_err());
            assert_eq!(d.nodes.len(), nodes);
        }
    }

    #[test]
    fn a_copy_of_a_point_on_an_edge_or_a_vertex_goes_along_the_edge() {
        let (mut d, mesh, form) = block();
        let is = |v: usize, p: P3| (0..3).all(|k| (mesh.vertices[v][k] - p[k]).abs() < 1e-6);
        let (a, b) = ([0., 0., 200.], [1000., 0., 200.]);
        let edge = mesh.edges().iter().position(|[u, v]| is(*u, a) && is(*v, b) || is(*u, b) && is(*v, a)).unwrap();
        let on = hosted(&mut d, Host::Edge { form: form.clone(), topology: mesh.topology(), edge, parameter: Expr::Number(0.5) });
        let made = copy(&mut d, &on, [300., 40., 0.], true).unwrap();
        near(at(&d, &made[0]), [800., 0., 200.]);
        assert!(matches!(host(&d, &made[0]), Host::Edge { .. }));
        near(at(&d, &on), [500., 0., 200.]);
        let vertex = (0..mesh.vertices.len()).find(|v| is(*v, a)).unwrap();
        let on = hosted(&mut d, Host::Vertex { form, topology: mesh.topology(), vertex });
        let made = copy(&mut d, &on, [300., 0., 0.], true).unwrap();
        near(at(&d, &made[0]), [300., 0., 200.]);
        assert!(copy(&mut d, &on, [-300., -300., 0.], true).is_err(), "nowhere on the form but on the original");
    }
}

#[test]
fn a_detail_group_goes_up_in_its_section_and_not_with_no_view_given() {
    let mut s = Session::new();
    let view = id_of(&run(&mut s, "section", json!({"start": [0.0, -1000.0], "end": [6000.0, -1000.0]})));
    let line = id_of(&run(&mut s, "detail_line", json!({"view": view, "start": [1000.0, 500.0], "end": [2000.0, 500.0]})));
    let made = run(&mut s, "create_group", json!({"ids": [line]}));
    let group = one_of(&s, &s.model.elements.keys().copied().collect::<Vec<_>>(), "detailgroup");
    assert!(s.execute("copy", &json!({"ids": [group], "by": [0.0, 0.0, 700.0]})).is_err(), "{made}");
    run(&mut s, "copy", json!({"view": view, "ids": [group], "by": [0.0, 700.0]}));
}

#[test]
fn a_copy_in_a_section_takes_its_annotation_along_and_up_in_it_and_the_model_as_far() {
    let mut s = Session::new();
    // A section along y, so its axes are not the plan's.
    let w = wall(&mut s, [0.0, 0.0], [0.0, 6000.0]);
    let view = id_of(&run(&mut s, "section", json!({"start": [3000.0, -1000.0], "end": [3000.0, 7000.0]})));
    let line = id_of(&run(&mut s, "detail_line", json!({"view": view, "start": [1000.0, 500.0], "end": [2000.0, 500.0]})));
    let out = run(&mut s, "copy", json!({"view": view, "ids": [w, line], "by": [700.0, 300.0]}));
    let made = ids(&out);
    let (cw, cl) = (one_of(&s, &made, "wall"), one_of(&s, &made, "line"));
    let Some(Element::DetailLine(l)) = s.model.elements.get(cl) else { panic!() };
    let [a, b] = [l.curve.points()[0], l.curve.points()[1]];
    assert!(a.dist(crate::geom::P2(1700.0, 800.0)) < 1e-6 && b.dist(crate::geom::P2(2700.0, 800.0)) < 1e-6, "{a:?} {b:?}");
    let (was, now) = (s.model.wall(w).unwrap().clone(), s.model.wall(cw).unwrap().clone());
    assert!(now.start.dist(was.start + crate::geom::P2(0.0, 700.0)) < 1e-6, "{:?}", now.start);
    assert!((s.model.base_z(&now) - s.model.base_z(&was) - 300.0).abs() < 1e-6);
    // Another view's annotation, a third number, and a plan are refused.
    let other = id_of(&run(&mut s, "section", json!({"start": [-3000.0, 7000.0], "end": [-3000.0, -1000.0]})));
    for p in [
        json!({"view": other, "ids": [line], "by": [1.0, 1.0]}),
        json!({"view": view, "ids": [line], "by": [1.0, 1.0, 1.0]}),
        json!({"view": 100000, "ids": [w], "by": [1.0, 1.0]}),
    ] {
        assert!(s.execute("copy", &p).is_err(), "{p}");
    }
}

#[test]
fn a_copys_reply_says_which_came_along_unselected() {
    for way in WAYS {
        let mut s = Session::new();
        let (a, b, d) = locked_pair(&mut s);
        let reply = |s: &mut Session, of: &[Id]| match way {
            Way::Copy => run(s, "copy", json!({"ids": of, "by": [0.0, 20000.0]})),
            Way::Paste => {
                run(s, "copy_to_clipboard", json!({"ids": of, "view": 100000}));
                run(s, "paste", json!({"view": 100000, "by": [0.0, 40000.0]}))
            }
        };
        let out = reply(&mut s, &[a, b]);
        assert_eq!((ids(&out).len(), out["along"].as_array().map(Vec::len)), (3, Some(1)), "{way:?}: {out}");
        // Selected, it isn't along.
        let out = reply(&mut s, &[a, b, d]);
        assert!(ids(&out).len() == 3 && out.get("along").is_none(), "{way:?}: {out}");
    }
}
