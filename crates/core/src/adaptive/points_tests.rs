//! A placed adaptive component's points in the project, as the window and agents drive them: each a part with an id and a
//! GUID of its own, the Adaptive Points category a view shows or hides, what a view shows of them, and `adaptive_host`,
//! which puts one on a divided surface's node or frees it where it stands.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::divided::PointHost;
use super::points::{self, PointId, Shown};
use super::{Frame, Show, four_point_panel};
use crate::engine::Session;
use crate::model::{Element, Id, Model};
use crate::view3d::P3;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn id(v: &Value) -> Id {
    v.as_u64().unwrap_or_else(|| panic!("{v} is no id"))
}

fn near(a: P3, b: P3) {
    assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6), "{a:?} is not {b:?}");
}

/// A project with the four-point panel as `Panel`, and a mass 6 m by 4 m and 9 m high whose south face is divided 6 by 9: a
/// node every metre each way, node (u, v) at [1000 u, 0, 1000 v].
fn tower() -> (Session, Id, Id) {
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Panel", "types": {"A": {}}, "adaptive": four_point_panel()}));
    let mass = id(&run(&mut s, "mass", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "height": 9000}))["id"]);
    let surface = id(&run(&mut s, "divide_surface", json!({"mass": mass, "faces": [0], "u": {"number": 6}, "v": {"number": 9}}))["ids"][0]);
    (s, mass, surface)
}

/// A panel of family `family` placed free, its points 1 to 4 at `corners` in the project.
fn free_of(s: &mut Session, family: &str, corners: [P3; 4]) -> Id {
    let frames: serde_json::Map<String, Value> = (1..=4u32).zip(corners).map(|(n, at)| (n.to_string(), json!(Frame::at(at)))).collect();
    id(&run(s, "adaptive_place", json!({"family": family, "placements": [{"adaptive": {"frames": frames}}]}))["ids"][0])
}

/// A `Panel` 1200 by 900 lying at height `z`, its point 1 at (`x`, `y`).
fn free(s: &mut Session, x: f64, y: f64, z: f64) -> Id {
    free_of(s, "Panel", [[x, y, z], [x + 1200., y, z], [x + 1200., y + 900., z], [x, y + 900., z]])
}

fn point_ids(s: &Session, id: Id) -> Vec<PointId> {
    let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!("{id} is no component") };
    c.point_ids.clone()
}

/// Where component `id`'s point `n` stands in the project.
fn at(s: &Session, id: Id, n: u32) -> P3 {
    let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!("{id} is no component") };
    s.model.adaptive_points(c).into_iter().find(|(k, _)| *k == n).map(|(_, f)| f.origin).unwrap_or_else(|| panic!("{id} has no point {n}"))
}

fn hosts(s: &Session, id: Id) -> BTreeMap<u32, PointHost> {
    let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!("{id} is no component") };
    c.adaptive.as_ref().map(|a| a.hosts.clone()).unwrap_or_default()
}

/// What view `view` shows of the adaptive points with `selected` selected, as (instance, number) pairs.
fn shown(m: &Model, view: Option<Id>, selected: &[Id]) -> Vec<(Id, u32)> {
    let selected: BTreeSet<Id> = selected.iter().copied().collect();
    points::in_view(m, view, &selected).iter().map(|p| (p.instance, p.number)).collect()
}

fn level(s: &Session) -> Id {
    s.model.levels().first().map(|(id, _)| *id).expect("a level")
}

#[test]
fn each_placed_point_is_a_part_with_an_id_and_a_guid_of_its_own() {
    let (mut s, _, _) = tower();
    let a = free(&mut s, 0., -2000., 0.);
    let b = free(&mut s, 3000., -2000., 0.);
    let (pa, pb) = (point_ids(&s, a), point_ids(&s, b));
    assert_eq!(pa.iter().map(|p| p.number).collect::<Vec<_>>(), [1, 2, 3, 4]);
    assert_eq!(pb.iter().map(|p| p.number).collect::<Vec<_>>(), [1, 2, 3, 4]);
    // Two point 1s, each its own: ids and GUIDs that no element, entry or other point has.
    let ids: BTreeSet<Id> = pa.iter().chain(&pb).map(|p| p.id).collect();
    let guids: BTreeSet<_> = pa.iter().chain(&pb).map(|p| p.guid).collect();
    assert_eq!((ids.len(), guids.len()), (8, 8), "{pa:?} {pb:?}");
    for p in pa.iter().chain(&pb) {
        assert!(p.id >= crate::ids::FIRST_ID && !p.guid.is_nil(), "{p:?}");
        assert!(s.model.elements.get(p.id).is_none() && s.model.library.get(p.id).is_none(), "{} is another's id", p.id);
    }
    // Each found again by its id, as the library lists it.
    assert_eq!(points::point_of(&s.model, pa[0].id), Some((a, 1)));
    assert_eq!(points::point_of(&s.model, pb[0].id), Some((b, 1)));
    assert_eq!(points::point_of(&s.model, a), None);
    let part = s.model.library.part(pb[2].id).expect("a part of the library");
    assert_eq!((part.what, part.index), (points::PART, 2));
    assert!(s.model.library_in_step());
    // They keep them as the panel moves; a copy has its own.
    run(&mut s, "move", json!({"ids": [a], "by": [0, -500]}));
    assert_eq!(point_ids(&s, a), pa);
    let copy = id(&run(&mut s, "copy", json!({"ids": [a], "by": [0, -3000]}))["ids"][0]);
    assert_eq!(point_ids(&s, a), pa, "the original keeps its points' ids");
    let pc = point_ids(&s, copy);
    assert_eq!(pc.len(), 4);
    assert!(pc.iter().all(|p| !ids.contains(&p.id) && !guids.contains(&p.guid) && p.id != 0), "the copy's are its own: {pc:?}");
    // Saved and read again, they are the same.
    let (back, left_out) = Model::read(&serde_json::to_string(&*s.model).unwrap()).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(back.elements.get(a), s.model.elements.get(a));
}

#[test]
fn a_file_from_before_gets_its_points_ids_at_its_first_command_and_a_family_of_more_points_more() {
    let (mut s, _, _) = tower();
    let a = free(&mut s, 0., -2000., 0.);
    // A file of a version before: its components hold no points' ids.
    let mut file = serde_json::to_value(&*s.model).unwrap();
    let text = file.to_string();
    assert!(text.contains("point_ids"));
    fn strip(v: &mut Value) {
        match v {
            Value::Object(o) => {
                o.remove("point_ids");
                o.values_mut().for_each(strip);
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut file);
    let (old, left_out) = Model::read(&file.to_string()).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    let mut t = Session::new();
    t.model = std::sync::Arc::new(old);
    assert!(point_ids(&t, a).is_empty());
    run(&mut t, "move", json!({"ids": [a], "by": [10, 0]}));
    let given = point_ids(&t, a);
    assert_eq!(given.iter().map(|p| p.number).collect::<Vec<_>>(), [1, 2, 3, 4]);
    assert!(given.iter().all(|p| p.id != 0 && !p.guid.is_nil()) && t.model.library_in_step());
    // The family given a fifth point: each panel gets one more, its first four kept.
    let mut five = four_point_panel();
    let mut p5 = five.nodes[0].clone();
    p5.id = "p5".into();
    if let super::Operation::Point { host: super::Host::Adaptive { number, frame, .. }, .. } = &mut p5.operation {
        *number = 5;
        frame.origin = [600., 450., 0.];
    }
    five.nodes.insert(4, p5);
    let before = point_ids(&s, a);
    run(&mut s, "family", json!({"name": "Panel", "types": {"A": {}}, "adaptive": five}));
    let after = point_ids(&s, a);
    assert_eq!(after.iter().map(|p| p.number).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
    assert_eq!(&after[..4], &before[..], "the four it had keep theirs");
    assert!(after[4].id != 0 && s.model.library_in_step());
}

#[test]
fn adaptive_points_are_off_until_a_view_shows_them_and_a_selected_instance_shows_its_own() {
    let (mut s, _, _) = tower();
    let a = free(&mut s, 0., -2000., 0.);
    let b = free(&mut s, 3000., -2000., 0.);
    // Off in every view to begin with: the 3D view, a plan.
    assert!(shown(&s.model, None, &[]).is_empty());
    assert!(shown(&s.model, Some(level(&s)), &[]).is_empty());
    // A selected instance shows its points wherever the category is off, numbered (Always, the family's default).
    let selected = points::in_view(&s.model, None, &BTreeSet::from([a]));
    assert_eq!(selected.iter().map(|p| (p.instance, p.number)).collect::<Vec<_>>(), [(a, 1), (a, 2), (a, 3), (a, 4)]);
    assert!(selected.iter().all(|p| p.numbered && !p.selected && p.host.is_none()));
    near(selected[1].frame.origin, [1200., -2000., 0.]);
    assert_eq!(selected[0].id, point_ids(&s, a)[0].id);
    // Shown in the 3D view, every instance's: two point 1s, each with its own id.
    run(&mut s, "graphics", json!({"view": "{3D}", "show": ["Adaptive Points"]}));
    let all = points::in_view(&s.model, None, &BTreeSet::new());
    assert_eq!(all.len(), 8);
    let ones: Vec<&Shown> = all.iter().filter(|p| p.number == 1).collect();
    assert_eq!(ones.iter().map(|p| p.instance).collect::<BTreeSet<_>>(), BTreeSet::from([a, b]));
    assert_ne!(ones[0].id, ones[1].id);
    // Shown in that view only: the plan has them off still.
    assert!(shown(&s.model, Some(level(&s)), &[]).is_empty());
    // A view that hides an instance hides its points, selected or not.
    run(&mut s, "graphics", json!({"view": "{3D}", "hide_elements": [b]}));
    assert!(shown(&s.model, None, &[b]).iter().all(|(i, _)| *i == a));
    // Hidden again, they are off.
    run(&mut s, "graphics", json!({"view": "{3D}", "hide": ["adaptive points"]}));
    assert!(shown(&s.model, None, &[]).is_empty());
    // A view filter can't pick them: it filters elements of a schedule's categories.
    assert!(s.execute("filter", &json!({"name": "Points", "categories": ["Adaptive Points"]})).is_err());
    assert!(crate::graphics::off_unless_shown(points::CATEGORY) && crate::graphics::drawn(points::CATEGORY));
}

#[test]
fn a_plan_shows_the_points_its_range_reaches_and_a_section_those_in_its_band() {
    let (mut s, _, _) = tower();
    let low = free(&mut s, 0., -2000., 0.);
    let high = free(&mut s, 3000., -2000., 5000.);
    let plan = level(&s);
    run(&mut s, "graphics", json!({"view": plan, "show": ["Adaptive Points"]}));
    let in_plan = shown(&s.model, Some(plan), &[]);
    assert_eq!(in_plan, [(low, 1), (low, 2), (low, 3), (low, 4)], "the high panel is over the plan's top");
    // A section along y = -1500, looking north: it sees the points north of its line, those at y = -1100.
    let section = id(&run(&mut s, "section", json!({"start": [-1000, -1500], "end": [7000, -1500]}))["id"]);
    assert!(shown(&s.model, Some(section), &[]).is_empty(), "off in the section until it shows them");
    run(&mut s, "graphics", json!({"view": section, "show": ["Adaptive Points"]}));
    let in_section = shown(&s.model, Some(section), &[]);
    assert_eq!(in_section, [(low, 3), (low, 4), (high, 3), (high, 4)]);
    // A sheet shows none: they are never printed.
    let sheet = id(&run(&mut s, "sheet", json!({"number": "A1", "name": "Plan"}))["id"]);
    assert!(shown(&s.model, Some(sheet), &[low]).is_empty());
}

#[test]
fn a_points_number_shows_as_its_family_says_and_a_click_picks_the_nearest() {
    let (mut s, _, _) = tower();
    let mut d = four_point_panel();
    d.nodes[1].appearance.show_number = Some(Show::Never);
    d.nodes[2].appearance.show_number = Some(Show::WhenSelected);
    run(&mut s, "family", json!({"name": "Numbered", "types": {"A": {}}, "adaptive": d}));
    let a = free_of(&mut s, "Numbered", [[0., -2000., 0.], [1200., -2000., 0.], [1200., -1100., 0.], [0., -1100., 0.]]);
    let numbered = |s: &Session, selected: &[Id]| -> Vec<(u32, bool, bool)> {
        let selected: BTreeSet<Id> = selected.iter().copied().collect();
        points::in_view(&s.model, None, &selected).iter().map(|p| (p.number, p.numbered, p.selected)).collect()
    };
    assert_eq!(numbered(&s, &[a]), [(1, true, false), (2, false, false), (3, true, false), (4, true, false)]);
    run(&mut s, "graphics", json!({"view": "{3D}", "show": ["Adaptive Points"]}));
    assert_eq!(numbered(&s, &[]), [(1, true, false), (2, false, false), (3, false, false), (4, true, false)]);
    // Point 3 selected itself, by its own id: it is numbered, and marked.
    let three = point_ids(&s, a)[2].id;
    assert_eq!(numbered(&s, &[three]), [(1, true, false), (2, false, false), (3, true, true), (4, true, false)]);
    // A click picks the nearest point within reach, in the plane the caller sees them in: here, the plan's millimetres.
    let all = points::in_view(&s.model, None, &BTreeSet::new());
    let flat = |p: P3| Some([p[0], p[1]]);
    assert_eq!(points::pick(&all, [1150., -1950.], 100., flat), Some((a, 2)));
    assert_eq!(points::pick(&all, [600., -1500.], 100., flat), None, "none within reach");
    assert_eq!(points::pick(&all, [1150., -1950.], 100., |_| None), None, "none the view sees");
}

#[test]
fn a_point_put_on_a_node_stands_on_it_and_follows_it_and_freed_stays_where_it_is() {
    let (mut s, mass, surface) = tower();
    let panel = free(&mut s, 0., -1000., 0.);
    let ids = point_ids(&s, panel);
    let r = run(&mut s, "adaptive_host", json!({"id": panel, "number": 1, "host": {"on": "node", "surface": surface, "u": 2, "v": 3}}));
    assert_eq!((r["id"].as_u64(), r["number"].as_u64()), (Some(panel), Some(1)), "{r}");
    near(at(&s, panel, 1), [2000., 0., 3000.]);
    assert_eq!(hosts(&s, panel).get(&1), Some(&PointHost::Node { surface: s.model.guid(surface), u: 2, v: 3 }));
    near(at(&s, panel, 2), [1200., -1000., 0.]);
    // What the view shows of it says what it stands on.
    let seen = points::in_view(&s.model, None, &BTreeSet::from([panel]));
    assert_eq!(seen[0].host, Some(PointHost::Node { surface: s.model.guid(surface), u: 2, v: 3 }));
    // It follows its node as the mass moves.
    run(&mut s, "move", json!({"ids": [mass], "by": [500, 0]}));
    near(at(&s, panel, 1), [2500., 0., 3000.]);
    // Freed, it stays where it stands, and the mass moves without it.
    run(&mut s, "adaptive_host", json!({"id": panel, "number": 1, "host": null}));
    assert!(hosts(&s, panel).is_empty());
    near(at(&s, panel, 1), [2500., 0., 3000.]);
    run(&mut s, "move", json!({"ids": [mass], "by": [500, 0]}));
    near(at(&s, panel, 1), [2500., 0., 3000.]);
    // By the point's own id, or its GUID: onto a node again.
    let [one, two] = [ids[0], ids[1]];
    run(&mut s, "adaptive_host", json!({"id": one.id, "host": {"on": "node", "surface": surface, "u": 0, "v": 0}}));
    near(at(&s, panel, 1), [1000., 0., 0.]);
    run(&mut s, "adaptive_host", json!({"id": two.guid, "host": {"on": "node", "surface": surface, "u": 1, "v": 0}}));
    near(at(&s, panel, 2), [2000., 0., 0.]);
    assert_eq!(point_ids(&s, panel), ids, "its points keep their ids through all of it");
    // Freeing a point that is free changes nothing: no step to undo.
    let steps = s.steps(false).len();
    run(&mut s, "adaptive_host", json!({"id": panel, "number": 3, "host": null}));
    assert_eq!(s.steps(false).len(), steps);
    // A copy's points stand on no node; the original's still do.
    let copy = id(&run(&mut s, "copy", json!({"ids": [panel], "by": [0, -3000]}))["ids"][0]);
    assert!(hosts(&s, copy).is_empty() && hosts(&s, panel).len() == 2);
    // Put on a node of a surface that goes, it lets go of it where it stands.
    run(&mut s, "delete", json!({"ids": [surface]}));
    assert!(hosts(&s, panel).is_empty());
    near(at(&s, panel, 1), [1000., 0., 0.]);
}

#[test]
fn adaptive_host_says_what_to_fix() {
    let (mut s, mass, surface) = tower();
    let panel = free(&mut s, 0., -1000., 0.);
    // One placed on the family's test placement, no frames of its own, takes a host as well.
    let plain = id(&run(&mut s, "component", json!({"family": "Panel", "at": [0, -5000]}))["id"]);
    run(&mut s, "adaptive_host", json!({"id": plain, "number": 4, "host": {"on": "node", "surface": surface, "u": 6, "v": 9}}));
    near(at(&s, plain, 4), [6000., 0., 9000.]);
    run(&mut s, "family", json!({"name": "Box", "types": {"A": {}}}));
    let boxed = id(&run(&mut s, "component", json!({"family": "Box", "at": [0, -8000]}))["id"]);
    let node = |surface: Id, u: u64, v: u64| json!({"on": "node", "surface": surface, "u": u, "v": v});
    for (p, says) in [
        (json!({"id": panel, "number": 0, "host": null}), "`number`"),
        (json!({"id": panel, "number": 4_294_967_296_u64, "host": null}), "`number`"),
        (json!({"id": panel, "number": 9, "host": null}), "no adaptive point 9"),
        (json!({"id": panel, "host": null}), "`number`"),
        (json!({"id": panel, "number": 2}), "`host`"),
        (json!({"id": panel, "number": 2, "host": node(mass, 0, 0)}), "no divided surface"),
        (json!({"id": panel, "number": 2, "host": node(surface, 7, 0)}), "nodes run from"),
        (json!({"id": panel, "number": 2, "host": node(surface, 0, u64::from(u32::MAX) + 1)}), "`host`"),
        (json!({"id": panel, "number": 2, "host": {"on": "face"}}), "`host`"),
        (json!({"id": panel, "number": 2, "host": null, "to": [0, 0, 0]}), "to"),
        (json!({"id": mass, "number": 1, "host": null}), "not a component"),
        (json!({"id": boxed, "number": 1, "host": null}), "not of an adaptive family"),
        (json!({"id": 999, "host": null}), "no element"),
        (json!({"id": "nope", "number": 1, "host": null}), "not an element id"),
        (json!({"number": 1, "host": null}), "`id`"),
    ] {
        let e = s.execute("adaptive_host", &p).unwrap_err();
        assert!(e.contains(says), "{p}: {e}");
    }
    // A pinned panel's points stay where they are.
    run(&mut s, "pin", json!({"ids": [panel]}));
    let e = s.execute("adaptive_host", &json!({"id": panel, "number": 1, "host": node(surface, 0, 0)})).unwrap_err();
    assert!(e.contains("pinned"), "{e}");
}

#[test]
fn a_grouped_panel_keeps_its_points_and_a_group_placed_again_gives_its_panel_points_of_its_own() {
    let (mut s, _, surface) = tower();
    // One placed by its points can't be grouped yet; one placed on the family's test placement can, and has its points.
    let panel = id(&run(&mut s, "component", json!({"family": "Panel", "at": [0, -2000]}))["id"]);
    let mine = point_ids(&s, panel);
    assert_eq!(mine.iter().map(|p| p.number).collect::<Vec<_>>(), [1, 2, 3, 4]);
    let group = id(&run(&mut s, "create_group", json!({"ids": [panel], "name": "Pair"}))["id"]);
    assert_eq!(point_ids(&s, panel), mine);
    run(&mut s, "model_group", json!({"type": "Pair", "at": [0, -6000]}));
    let others: Vec<Id> = s
        .model
        .elements
        .iter()
        .filter(|(i, e)| **i != panel && matches!(e, Element::Component(c) if c.family == "Panel"))
        .map(|(i, _)| *i)
        .collect();
    assert_eq!(others.len(), 1, "the second group's panel");
    let theirs = point_ids(&s, others[0]);
    assert_eq!(theirs.iter().map(|p| p.number).collect::<Vec<_>>(), [1, 2, 3, 4]);
    assert!(theirs.iter().all(|p| p.id != 0 && !mine.iter().any(|q| q.id == p.id || q.guid == p.guid)), "{theirs:?} {mine:?}");
    assert!(s.model.library_in_step());
    // Moved as a whole, a group's panel keeps its points.
    run(&mut s, "move", json!({"ids": [group], "by": [100, 0]}));
    assert_eq!(point_ids(&s, panel), mine);
    // Put on a host from inside its group, it would change the group: refused, as any member's change.
    let e = s.execute("adaptive_host", &json!({"id": panel, "number": 1, "host": {"on": "node", "surface": surface, "u": 0, "v": 0}}));
    assert!(e.as_ref().is_err_and(|e| e.contains(crate::groups::CONFLICT)), "{e:?}");
    assert!(hosts(&s, panel).is_empty());
}
