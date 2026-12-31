//! FE-14: the Family Editor's clipboard (`family/clipboard.rs`): what Copy holds, what each Paste adds, and what neither does.

use std::collections::BTreeSet;

use serde_json::json;

use crate::curves::Curve;
use crate::engine::Session;
use crate::family::clipboard::{PasteRefused, SketchClip};
use crate::family::constraints::{CopyRefused, Copying, DimRef, DimView, FamilyDimension};
use crate::family::{CENTER_LEFT_RIGHT, Family, PlaneRef};
use crate::geom::P2;
use crate::ids::Guid;
use crate::model::Lock;
use crate::sketch::SketchLine;

const LEFT: &str = "fe140000-0000-4000-8000-000000000001";
const RIGHT: &str = "fe140000-0000-4000-8000-000000000002";
const EDGE: &str = "fe140000-0000-4000-8000-000000000003";
const BOX: &str = "fe140000-0000-4000-8000-000000000004";
const WING: &str = "fe140000-0000-4000-8000-000000000005";
const WIDTH: &str = "fe140000-0000-4000-8000-000000000006";
const LOCK: &str = "fe140000-0000-4000-8000-000000000007";
const PLAIN: &str = "fe140000-0000-4000-8000-000000000008";

fn g(s: &str) -> Guid {
    serde_json::from_value(json!(s)).unwrap()
}

/// Planes Left and Right (x ±500) labelled Width, Right locked 500 from Edge (x 1000), a plain dimension from Center
/// (Left/Right) to Edge; a box on Ref. Level and a wing drawn on Right.
fn family() -> Family {
    let plane =
        |guid: &str, name: &str, x: f64| json!({"guid": guid, "name": name, "start": [x, -1500, 0], "end": [x, 1500, 0], "up": [0, 0, 1]});
    let f = json!({
        "name": "Clip", "parameters": [{"name": "Width", "kind": "length", "value": 1000}], "types": {"A": {}},
        "ref_planes": [plane(LEFT, "Left", -500.0), plane(RIGHT, "Right", 500.0), plane(EDGE, "Edge", 1000.0)],
        "forms": [
            {"guid": BOX, "sketch": [
                {"start": [100, 100], "end": [400, 100]}, {"start": [400, 100], "end": [400, 400]},
                {"start": [400, 400], "end": [100, 400]}, {"start": [100, 400], "end": [100, 100]}
            ], "from": 0, "to": 300},
            {"guid": WING, "host": {"plane": RIGHT}, "profile": [[0, 0], [200, 0], [200, 100], [0, 100]], "from": 0, "to": 50}
        ],
        "dimensions": [
            {"guid": WIDTH, "view": "plan", "refs": [{"plane": LEFT}, {"plane": RIGHT}], "at": [0, 1200, 0], "label": "Width"},
            {"guid": LOCK, "view": "plan", "refs": [{"plane": RIGHT}, {"plane": EDGE}], "at": [0, 1300, 0], "locked": [{"segment": 0, "length": 500}]},
            {"guid": PLAIN, "view": "plan", "refs": [{"plane": CENTER_LEFT_RIGHT}, {"plane": EDGE}], "at": [0, -1300, 0]}
        ]
    });
    let mut s = Session::new();
    s.execute("family", &f).unwrap_or_else(|e| panic!("{e}"));
    s.model.families["Clip"].clone()
}

fn planes(gs: &[&str]) -> Copying {
    Copying { planes: gs.iter().map(|s| g(s)).collect(), ..Copying::default() }
}

#[test]
fn a_clip_keeps_the_constraints_among_the_copies_and_counts_those_it_leaves() {
    let f = family();
    let clip = f.clip(&planes(&[LEFT, RIGHT])).unwrap();
    assert!(clip.model() && !clip.view_specific());
    assert_eq!(clip.count(), 2);
    // Width comes along; the lock from Right to Edge is left behind, and counted.
    assert_eq!(clip.dropped, 1);
    let pasted = f.paste(&clip).unwrap();
    assert_eq!(pasted.planes.len(), 2);
    assert_eq!(pasted.dimensions.len(), 1);
    let width = &pasted.dimensions[0];
    assert_eq!(width.label.as_deref(), Some("Width"));
    let new: BTreeSet<Guid> = pasted.planes.iter().map(|p| p.guid).collect();
    assert!(width.refs.iter().all(|r| matches!(r, DimRef::Plane(p) if new.contains(p))), "{:?}", width.refs);
    assert!(pasted.selected.is_empty(), "Width wasn't selected");
    // Each paste has GUIDs of its own, none the originals'.
    let again = f.paste(&clip).unwrap();
    let all: BTreeSet<Guid> = pasted.planes.iter().chain(&again.planes).map(|p| p.guid).collect();
    assert_eq!(all.len(), 4);
    assert!(!all.contains(&g(LEFT)) && !all.contains(&g(RIGHT)));
    assert_ne!(pasted.dimensions[0].guid, again.dimensions[0].guid);
    // Pasted into the family, every type solves and builds with them.
    let mut with = f.clone();
    with.planes.extend(pasted.planes);
    with.dimensions.extend(pasted.dimensions);
    let v = with.values("A", &Default::default()).unwrap();
    with.solve(&v).unwrap();
    with.check(&|_| true).unwrap();
}

#[test]
fn a_paste_brings_a_lock_to_what_wasnt_copied_only_where_it_holds_as_the_family_stands_then() {
    let f = family();
    let v = f.values("A", &Default::default()).unwrap();
    let clip = f.clip(&planes(&[RIGHT])).unwrap();
    // Right is locked 500 from Edge, and Width labels Left to it: up its own line each holds, but the copy can't be held by both,
    // as the family is solved with either and not with the two. Width, the first, comes.
    let (up, dropped) = f.paste_by(&clip, &v, [0.0, 400.0, 0.0]).unwrap();
    assert_eq!((up.dimensions.len(), dropped), (1, 1), "{:?}", up.dimensions);
    let held = |ds: &[FamilyDimension]| {
        let mut with = f.clone();
        with.planes.extend(up.planes.iter().cloned());
        with.dimensions.extend(ds.iter().cloned());
        with.solve(&v).is_ok()
    };
    let mut lock = f.dimensions.iter().find(|d| d.guid == g(LOCK)).unwrap().clone();
    lock.guid = Guid::new();
    lock.refs.iter_mut().filter(|r| **r == DimRef::Plane(g(RIGHT))).for_each(|r| *r = DimRef::Plane(up.planes[0].guid));
    let width = up.dimensions[0].clone();
    assert_eq!(width.label.as_deref(), Some("Width"));
    assert!(held(std::slice::from_ref(&width)) && held(std::slice::from_ref(&lock)) && !held(&[width, lock]));
    let right = up.planes[0].guid;
    assert!(up.dimensions.iter().all(|d| d.refs.contains(&DimRef::Plane(right)) && !d.refs.contains(&DimRef::Plane(g(RIGHT)))));
    // Across, neither does.
    let (over, dropped) = f.paste_by(&clip, &v, [300.0, 0.0, 0.0]).unwrap();
    assert_eq!((over.dimensions.len(), dropped), (0, 2));
    // Edge moved since, or gone: its lock isn't brought back, which would pull it or name nothing.
    let mut moved = f.clone();
    moved.dimensions.retain(|d| d.guid != g(LOCK));
    for p in moved.planes.iter_mut().filter(|p| p.guid == g(EDGE)) {
        (p.start[0], p.end[0]) = (1200.0, 1200.0);
    }
    let mut gone = moved.clone();
    gone.planes.retain(|p| p.guid != g(EDGE));
    gone.dimensions.retain(|d| d.guid != g(PLAIN));
    for with in [moved, gone] {
        let (made, dropped) = with.paste_by(&clip, &v, [0.0, 0.0, 0.0]).unwrap();
        assert_eq!((made.dimensions.len(), dropped), (1, 1), "{:?}", made.dimensions);
        assert_eq!(made.dimensions[0].label.as_deref(), Some("Width"));
    }
}

#[test]
fn a_paste_follows_a_label_whose_value_changed_and_drops_one_the_family_no_longer_has() {
    let mut f = family();
    // Width locked besides its label, as Family Types' Lock leaves it.
    let width = f.dimensions.iter_mut().find(|d| d.guid == g(WIDTH)).unwrap();
    width.locked = vec![Lock { segment: 0, length: 1000.0 }];
    let clip = f.clip(&planes(&[LEFT])).unwrap();
    let mut wider = f.clone();
    wider.parameters.iter_mut().find(|p| p.name == "Width").unwrap().value = serde_json::from_value(json!(1400)).unwrap();
    wider.dimensions.retain(|d| d.guid == g(WIDTH));
    wider.dimensions.iter_mut().for_each(|d| d.locked.clear());
    // Right went out with it; Left stayed.
    for p in wider.planes.iter_mut().filter(|p| p.guid == g(RIGHT)) {
        (p.start[0], p.end[0]) = (900.0, 900.0);
    }
    let now = wider.values("A", &Default::default()).unwrap();
    let (made, dropped) = wider.paste_by(&clip, &now, [0.0, 0.0, 0.0]).unwrap();
    assert_eq!((made.dimensions.len(), dropped), (1, 0), "{:?}", made.dimensions);
    assert_eq!(made.dimensions[0].label.as_deref(), Some("Width"));
    assert!(made.dimensions[0].locked.iter().all(|l| (l.length - 1400.0).abs() < 1e-3), "{:?}", made.dimensions);
    // The parameter gone: the paste goes on without it.
    let mut without = f.clone();
    without.dimensions.retain(|d| d.guid != g(WIDTH));
    without.parameters.clear();
    let none = without.values("A", &Default::default()).unwrap();
    let (made, dropped) = without.paste_by(&clip, &none, [0.0, 0.0, 0.0]).unwrap();
    assert_eq!((made.planes.len(), made.dimensions.len(), dropped), (1, 0, 1), "{:?}", made.dimensions);
}

#[test]
fn a_label_among_what_is_pasted_goes_where_the_family_has_no_such_parameter() {
    let f = family();
    let mut without = f.clone();
    without.dimensions.retain(|d| d.guid != g(WIDTH));
    without.parameters.clear();
    let v = without.values("A", &Default::default()).unwrap();
    // Not selected, Width came for its constraint alone: it goes. Selected, it stays, measuring.
    let mut chosen = planes(&[LEFT, RIGHT]);
    let own = |c: &Copying| {
        let (made, dropped) = without.paste_by(&f.clip(c).unwrap(), &v, [0.0, 0.0, 0.0]).unwrap();
        let mut with = without.clone();
        with.planes.extend(made.planes.iter().cloned());
        with.dimensions.extend(made.dimensions.iter().cloned());
        with.check(&|_| true).unwrap();
        assert!(dropped >= 1 && made.dimensions.iter().all(|d| d.label.is_none()), "{:?}", made.dimensions);
        // The lock to Edge, which wasn't copied, comes besides, with no original among the clip's.
        assert_eq!(made.dimensions.len(), made.dimensions_of.len() + 1);
        made.selected.len()
    };
    assert_eq!(own(&chosen), 0);
    chosen.dimensions.push(g(WIDTH));
    assert_eq!(own(&chosen), 1);
}

#[test]
fn a_reporting_label_never_sets_a_lock_and_one_that_no_longer_drives_goes() {
    // Width measured, not given: 1000 is only what it was; the planes are 1300 apart, and locked so.
    let mut f = family();
    f.dimensions.retain(|d| d.guid == g(WIDTH));
    f.dimensions[0].locked = vec![Lock { segment: 0, length: 1300.0 }];
    let clip = |f: &Family, gs: &[&str]| f.clip(&planes(gs)).unwrap();
    let driving = clip(&f, &[LEFT, RIGHT]);
    f.parameters.iter_mut().find(|p| p.name == "Width").unwrap().reporting = true;
    for p in f.planes.iter_mut().filter(|p| p.guid == g(RIGHT)) {
        (p.start[0], p.end[0]) = (800.0, 800.0);
    }
    let v = f.values("A", &Default::default()).unwrap();
    let mut cut = f.clone();
    cut.planes.retain(|p| p.guid != g(RIGHT));
    cut.dimensions.clear();
    let (made, _) = cut.paste_by(&clip(&f, &[RIGHT]), &v, [0.0; 3]).unwrap();
    let locks: Vec<f64> = made.dimensions.iter().flat_map(|d| &d.locked).map(|l| l.length).collect();
    assert_eq!(locks, [1300.0], "{:?}", made.dimensions);
    // Copied while Width drove the two, pasted where it reports.
    let (made, dropped) = f.paste_by(&driving, &v, [0.0; 3]).unwrap();
    assert!(dropped >= 1 && made.dimensions.iter().all(|d| d.label.is_none()), "{:?}", made.dimensions);
}

#[test]
fn of_two_locks_a_copy_keeps_the_one_it_can_be_held_by() {
    // Right locked to Left and to Edge by one dimension: its copy up its own line is held by either, not by both.
    let mut f = family();
    let mut both = f.dimensions.iter().find(|d| d.guid == g(LOCK)).unwrap().clone();
    both.refs = [LEFT, RIGHT, EDGE].map(|p| DimRef::Plane(g(p))).to_vec();
    both.locked = vec![Lock { segment: 0, length: 1000.0 }, Lock { segment: 1, length: 500.0 }];
    f.dimensions = vec![both];
    let v = f.values("A", &Default::default()).unwrap();
    let (made, dropped) = f.copies_by(&planes(&[RIGHT]), &v, [0.0, 400.0, 0.0]).unwrap();
    assert_eq!((made.dimensions.len(), dropped), (1, 1), "{:?}", made.dimensions);
    assert_eq!(made.dimensions[0].locked, [Lock { segment: 0, length: 1000.0 }]);
}

#[test]
fn a_dimension_selected_with_what_it_measures_is_selected_in_the_paste() {
    let f = family();
    let mut c = planes(&[RIGHT, EDGE]);
    c.dimensions.push(g(LOCK));
    let clip = f.clip(&c).unwrap();
    // The lock comes along (selected and holding a constraint), Width to Left doesn't.
    assert_eq!(clip.dropped, 1);
    assert_eq!(clip.count(), 3);
    let pasted = f.paste(&clip).unwrap();
    assert_eq!(pasted.dimensions.len(), 1);
    assert_eq!(pasted.selected, vec![pasted.dimensions[0].guid]);
    assert_eq!(pasted.dimensions[0].locked, vec![Lock { segment: 0, length: 500.0 }]);
}

#[test]
fn a_copy_drawn_on_what_isnt_copied_needs_it_where_it_is_pasted() {
    let f = family();
    let wing = f.forms.iter().position(|x| x.guid == g(WING)).unwrap();
    let clip = f.clip(&Copying { forms: vec![wing], ..Copying::default() }).unwrap();
    let pasted = f.paste(&clip).unwrap();
    assert_eq!(pasted.forms[0].host, PlaneRef::Plane(g(RIGHT)), "drawn on the original's plane");
    assert_ne!(pasted.forms[0].guid, g(WING));
    // Right gone (cut, say): the wing has nothing to be drawn on.
    let mut gone = f.clone();
    gone.planes.retain(|p| p.guid != g(RIGHT));
    assert_eq!(gone.paste(&clip).unwrap_err(), PasteRefused::Host(g(RIGHT)));
    // The box, on Ref. Level, pastes anywhere: a datum is every family's.
    let boxed = f.clip(&Copying { forms: vec![0], ..Copying::default() }).unwrap();
    assert!(Family::default().paste(&boxed).is_ok());
}

#[test]
fn what_a_copy_refuses_the_clipboard_refuses() {
    let f = family();
    assert!(matches!(f.clip(&Copying { planes: vec![CENTER_LEFT_RIGHT], ..Copying::default() }), Err(CopyRefused::Datum(_))));
    assert!(f.clip(&Copying::default()).unwrap().is_empty());
}

#[test]
fn dimensions_copied_alone_are_pasted_into_views_measuring_the_same_references() {
    let f = family();
    let clip = f.clip(&Copying { dimensions: vec![g(PLAIN), g(WIDTH)], ..Copying::default() }).unwrap();
    assert!(clip.view_specific() && !clip.model());
    assert_eq!(clip.loose.len(), 2);
    // Width's label already holds in the plan: the copy measures without it, and it is counted.
    assert!(clip.loose.iter().all(|d| d.label.is_none() && d.locked.is_empty()));
    assert_eq!(clip.dropped, 1);
    assert_eq!(clip.views(), BTreeSet::from([DimView::Plan]));
    let pasted = f.paste_into_view(&clip, DimView::Ceiling).unwrap();
    assert!(pasted.iter().all(|d| d.view == DimView::Ceiling && d.guid != g(PLAIN) && d.guid != g(WIDTH)));
    let plain = &f.dimensions.iter().find(|d| d.guid == g(PLAIN)).unwrap().refs;
    assert!(pasted.iter().any(|d| d.refs == *plain), "{pasted:?}");
    let mut with = f.clone();
    with.dimensions.extend(pasted);
    with.check(&|_| true).unwrap();
    // Model elements aren't pasted into views, nor dimensions alone where they go.
    assert_eq!(f.paste(&clip).unwrap_err(), PasteRefused::Kind);
    let model = f.clip(&planes(&[LEFT])).unwrap();
    assert_eq!(f.paste_into_view(&model, DimView::Plan).unwrap_err(), PasteRefused::Kind);
    // What they measure gone: refused.
    let mut gone = f.clone();
    gone.planes.retain(|p| p.guid != g(EDGE));
    assert_eq!(gone.paste_into_view(&clip, DimView::Plan).unwrap_err(), PasteRefused::Gone);
}

fn line(a: (f64, f64), b: (f64, f64)) -> SketchLine {
    SketchLine {
        id: 7,
        guid: Guid::new(),
        curve: Curve::Poly { points: vec![P2(a.0, a.1), P2(b.0, b.1)], arcs: vec![0.0], closed: false },
        style: None,
        invisible: false,
        slope: None,
        defines_slope: None,
    }
}

fn lock(a: DimRef, b: DimRef) -> FamilyDimension {
    FamilyDimension {
        id: 0,
        guid: Guid::new(),
        pinned: false,
        view: DimView::Plan,
        refs: vec![a, b],
        at: [0.0; 3],
        label: None,
        locked: vec![Lock { segment: 0, length: 100.0 }],
        equal: false,
        alignment: false,
        kind: Default::default(),
    }
}

#[test]
fn a_sketchs_lines_paste_with_new_guids_and_the_locks_among_them() {
    let form = Guid::new();
    let (a, b, c) = (line((0.0, 0.0), (100.0, 0.0)), line((0.0, 100.0), (100.0, 100.0)), line((0.0, 300.0), (100.0, 300.0)));
    let s = |l: &SketchLine| DimRef::Sketch(form, l.guid);
    let among = lock(s(&a), s(&b));
    let across = lock(s(&b), s(&c));
    let plain = FamilyDimension { locked: Vec::new(), ..lock(s(&a), s(&b)) };
    let clip = SketchClip::of(form, 0, &[a.clone(), b.clone()], &[among.clone(), across, plain], &|_| false);
    assert_eq!(clip.constraints.len(), 1, "the lock between a and b; the plain dimension holds nothing");
    assert_eq!(clip.dropped, 1, "the lock from b to c, which isn't copied");
    assert_eq!(clip.centre(), Some(P2(50.0, 50.0)));
    let pasted = clip.paste(P2(1000.0, 0.0), [1000.0, 0.0, 0.0]);
    assert_eq!(pasted.lines.len(), 2);
    assert!(pasted.lines.iter().all(|l| l.guid != a.guid && l.guid != b.guid && l.id == 0));
    assert_eq!(pasted.lines[0].curve.points(), vec![P2(1000.0, 0.0), P2(1100.0, 0.0)]);
    let d = &pasted.constraints[0];
    assert_eq!(d.refs, vec![DimRef::Sketch(form, pasted.lines[0].guid), DimRef::Sketch(form, pasted.lines[1].guid)]);
    assert_ne!(d.guid, among.guid);
    assert_eq!(d.at, [1000.0, 0.0, 0.0]);
    // Twice: new GUIDs again.
    let again = clip.paste(P2(0.0, 0.0), [0.0; 3]);
    assert!(again.lines.iter().all(|l| pasted.lines.iter().all(|m| m.guid != l.guid)));
}
