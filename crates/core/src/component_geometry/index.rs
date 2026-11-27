//! A revision-updated grid of placed family geometry. A draw takes a small snapshot of its
//! candidates, releasing the index before rendering or asking for tessellated geometry.
use super::{Component, Key, Model};
use crate::bounds::Bounds;
use crate::family::Family;
use crate::geom::P2;
use crate::ids::{Guid, Id, RevisionSnapshot};
use crate::model::{Element, Types};
use crate::render::View;
use crate::shared::Identity;
use crate::view3d::P3;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Candidate {
    pub(crate) key: Arc<Key>,
    pub(crate) forms: bool,
    pub(crate) lines: bool,
}

pub(crate) type Candidates = BTreeMap<Id, Candidate>;

/// The viewport plus a screen's margin each way for pans and picks, in model coordinates.
pub(crate) fn window(view: View) -> Option<[P2; 2]> {
    if !view.scale.is_finite() || view.scale <= 0.0 || view.width == 0 || view.height == 0 {
        return None;
    }
    let [a, b] = view.shown();
    let delta = b - a;
    let window = [a - delta, b + delta];
    window.iter().all(|p| p.0.is_finite() && p.1.is_finite()).then_some(window)
}

#[derive(Clone)]
struct Local {
    forms: Bounds,
    lines: Option<Vec<P3>>,
}

fn local(m: &Model, c: &Component) -> Local {
    let Some(f) = m.families.get(&c.family) else {
        return Local { forms: Bounds::Unknown, lines: None };
    };
    // Nested symbols are drawn on the host's level and can extend beyond the model lines.
    let line_only = f.forms.is_empty()
        && f.adaptive.is_none()
        && (f.nested_instances.is_empty()
            || !f.any_placed_definition(|f| !f.symbols.is_empty() || !f.forms.is_empty() || f.adaptive.is_some()));
    let forms = if line_only { Bounds::Empty } else { super::local_envelope(m, c).map_or(Bounds::Unknown, Bounds::Box) };
    let lines = m.local_model_lines(c).ok().map(|lines| lines.into_iter().filter(|l| l.shown(None, true)).flat_map(|l| l.ends).collect());
    Local { forms, lines }
}

fn extent(m: &Model, c: &Component, local: &Local) -> (Bounds, Bounds) {
    let forms = match local.forms {
        Bounds::Box(b) => crate::bounds::place_component(m, c, b),
        other => other,
    };
    let lines = match &local.lines {
        None => Bounds::Unknown,
        Some(lines) if lines.is_empty() => Bounds::Empty,
        Some(lines) => {
            let place = m.component_placement(c);
            crate::bounds::padded(lines.iter().map(|p| place.place(*p)))
        }
    };
    (forms, lines)
}

fn overlaps(b: Bounds, w: [P2; 2], z: [f64; 2]) -> bool {
    match b {
        Bounds::Unknown => true,
        Bounds::Empty => false,
        Bounds::Box([a, b]) => b[0] >= w[0].0 && a[0] <= w[1].0 && b[1] >= w[0].1 && a[1] <= w[1].1 && b[2] >= z[0] && a[2] <= z[1],
    }
}

fn cells(w: [P2; 2], limit: u64) -> Option<Vec<(i64, i64)>> {
    let cell = |v: f64| (v / 4096.0).floor() as i64;
    let [a, b] = w;
    let (x0, y0, x1, y1) = (cell(a.0), cell(a.1), cell(b.0), cell(b.1));
    if x1 < x0 || y1 < y0 || x1.abs_diff(x0).saturating_add(1).saturating_mul(y1.abs_diff(y0).saturating_add(1)) > limit {
        return None;
    }
    Some((x0..=x1).flat_map(|x| (y0..=y1).map(move |y| (x, y))).collect())
}

fn memberships(forms: Bounds, lines: Bounds) -> Option<Vec<(i64, i64)>> {
    let mut out = BTreeSet::new();
    for part in [forms, lines] {
        match part {
            Bounds::Empty => {}
            Bounds::Unknown => return None,
            Bounds::Box([a, b]) => out.extend(cells([P2(a[0], a[1]), P2(b[0], b[1])], 256)?),
        }
    }
    Some(out.into_iter().collect())
}

struct Placed {
    key: Arc<Key>,
    forms: Bounds,
    lines: Bounds,
    symbols: Option<Guid>,
    dependencies: Vec<(Guid, Option<Id>)>,
    cells: Option<Vec<(i64, i64)>>,
    hosted: bool,
}

struct Index {
    state: (u64, u64),
    revisions: RevisionSnapshot,
    types: Identity<Types>,
    placed: BTreeMap<Id, Placed>,
    locals: BTreeMap<Arc<Key>, (Local, usize)>,
    grid: HashMap<(i64, i64), BTreeSet<Id>>,
    large: BTreeSet<Id>,
    symbols: BTreeMap<Guid, BTreeSet<Id>>,
    dependents: BTreeMap<Guid, BTreeSet<Id>>,
    known: BTreeMap<Id, Guid>,
    #[cfg(test)]
    refreshed: usize,
}

fn discard<K: std::hash::Hash + Eq>(table: &mut HashMap<K, BTreeSet<Id>>, key: &K, id: Id) {
    if let Some(ids) = table.get_mut(key) {
        ids.remove(&id);
        if ids.is_empty() {
            table.remove(key);
        }
    }
}
fn unrefer(table: &mut BTreeMap<Guid, BTreeSet<Id>>, key: &Guid, id: Id) -> bool {
    if let Some(ids) = table.get_mut(key) {
        ids.remove(&id);
        if ids.is_empty() {
            table.remove(key);
            return true;
        }
    }
    false
}

impl Index {
    fn new(m: &Model) -> Self {
        let mut index = Self {
            state: m.elements.state(),
            revisions: m.elements.revision_snapshot(),
            types: m.types.identity(),
            placed: Default::default(),
            locals: Default::default(),
            grid: Default::default(),
            large: Default::default(),
            symbols: Default::default(),
            dependents: Default::default(),
            known: Default::default(),
            #[cfg(test)]
            refreshed: 0,
        };
        for (&id, e) in m.elements.iter() {
            if let Element::Component(c) = e {
                index.put(m, id, e, c);
            }
        }
        index
    }
    fn put(&mut self, m: &Model, id: Id, e: &Element, c: &Component) {
        #[cfg(test)]
        {
            self.refreshed += 1;
        }
        let key = m.shape_key(c);
        let key = self.locals.get_key_value(&key).map_or_else(|| Arc::new(key.clone()), |(k, _)| Arc::clone(k));
        let (local, uses) = self.locals.entry(Arc::clone(&key)).or_insert_with(|| (local(m, c), 0));
        *uses += 1;
        let (forms, lines) = extent(m, c, local);
        let cells = memberships(forms, lines);
        match &cells {
            Some(cells) => {
                for &cell in cells {
                    self.grid.entry(cell).or_default().insert(id);
                }
            }
            None => {
                self.large.insert(id);
            }
        }
        let symbols = m.families.get(&c.family).is_some_and(|f| !f.symbols.is_empty()).then_some(c.level);
        if let Some(level) = symbols {
            self.symbols.entry(level).or_default().insert(id);
        }
        let mut refs: BTreeSet<_> = e.refs().into_iter().collect();
        if let Some(host) = c.host {
            let owner = host.host.guid();
            refs.insert(owner);
            if let Some(host) = m.elements.get(owner) {
                refs.extend(host.refs());
            }
        }
        let dependencies = refs
            .into_iter()
            .filter(|g| !g.is_nil() && Some(*g) != m.elements.guid(id))
            .map(|g| {
                self.dependents.entry(g).or_default().insert(id);
                let own = m.elements.id(g);
                if let Some(owner) = own {
                    self.known.insert(owner, g);
                }
                (g, own)
            })
            .collect();
        self.placed.insert(id, Placed { key, forms, lines, symbols, dependencies, cells, hosted: c.host.is_some() });
    }
    fn remove(&mut self, id: Id) {
        let Some(entry) = self.placed.remove(&id) else { return };
        if let Some((_, n)) = self.locals.get_mut(&entry.key) {
            *n -= 1;
            if *n == 0 {
                self.locals.remove(&entry.key);
            }
        }
        if let Some(cells) = entry.cells {
            for cell in cells {
                discard(&mut self.grid, &cell, id);
            }
        } else {
            self.large.remove(&id);
        }
        if let Some(level) = entry.symbols {
            unrefer(&mut self.symbols, &level, id);
        }
        for (g, owner) in entry.dependencies {
            if unrefer(&mut self.dependents, &g, id)
                && let Some(owner) = owner
                && self.known.get(&owner) == Some(&g)
            {
                self.known.remove(&owner);
            }
        }
    }
    fn update(&mut self, m: &Model) {
        if self.state == m.elements.state() && self.types.is_of(&m.types) {
            return;
        }
        let revisions = m.elements.revision_snapshot();
        let mut changed = revisions.changed_since(&self.revisions);
        let mut owners = BTreeSet::<Id>::new();
        for &id in &changed {
            for g in [m.elements.guid(id), self.known.get(&id).copied()].into_iter().flatten() {
                if let Some(ids) = self.dependents.get(&g) {
                    owners.extend(ids);
                }
            }
        }
        changed.extend(owners);
        if !self.types.is_of(&m.types) {
            changed.extend(self.placed.iter().filter(|(_, e)| e.hosted).map(|(&id, _)| id));
        }
        for id in changed {
            self.remove(id);
            if let Some(e @ Element::Component(c)) = m.elements.get(id) {
                self.put(m, id, e, c);
            }
        }
        self.types = m.types.identity();
        self.revisions = revisions;
        self.state = m.elements.state();
    }
    fn query(&self, w: [P2; 2], z: [f64; 2], level: Guid) -> Candidates {
        let mut ids = if let Some(cells) = cells(w, (self.placed.len() as u64).clamp(256, 65536)) {
            let mut ids = self.large.clone();
            for cell in cells {
                if let Some(found) = self.grid.get(&cell) {
                    ids.extend(found);
                }
            }
            ids
        } else {
            self.placed.keys().copied().collect()
        };
        if let Some(marked) = self.symbols.get(&level) {
            ids.extend(marked);
        }
        ids.into_iter()
            .filter_map(|id| {
                let p = self.placed.get(&id)?;
                let forms = overlaps(p.forms, w, z);
                let lines = overlaps(p.lines, w, z);
                (forms || lines || p.symbols == Some(level)).then(|| (id, Candidate { key: Arc::clone(&p.key), forms, lines }))
            })
            .collect()
    }
}

type Slot = Arc<Mutex<Option<Index>>>;
type Generation = (Identity<BTreeMap<String, Family>>, Slot);
#[derive(Default, Clone)]
pub(crate) struct Store(Arc<Mutex<Vec<Generation>>>);

fn slot(m: &Model) -> Slot {
    let mut generations = m.derived.component_index.0.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((_, index)) = generations.iter().find(|(id, _)| id.is_of(&m.families)) {
        return Arc::clone(index);
    }
    if generations.len() == 4 {
        generations.remove(0);
    }
    let slot = Arc::new(Mutex::new(None));
    generations.push((m.families.identity(), Arc::clone(&slot)));
    slot
}

pub(crate) fn candidates(m: &Model, w: [P2; 2], z: [f64; 2], level: Guid) -> Candidates {
    let slot = slot(m);
    let mut guard = slot.lock().unwrap_or_else(|error| {
        let mut guard = error.into_inner();
        *guard = None;
        slot.clear_poison();
        guard
    });
    match guard.as_mut() {
        Some(index) => index.update(m),
        None => *guard = Some(Index::new(m)),
    }
    guard.as_ref().unwrap().query(w, z, level)
}

#[cfg(test)]
pub(super) fn disabled() -> bool {
    WITHOUT.with(std::cell::Cell::get)
}
#[cfg(test)]
thread_local! { static WITHOUT:std::cell::Cell<bool> = const {std::cell::Cell::new(false)}; }

/// Full-scan selection for a test oracle, with no revision store or cell grid.
#[cfg(test)]
pub(crate) fn scan(m: &Model, w: [P2; 2], z: [f64; 2], level: Guid) -> Candidates {
    m.elements
        .iter()
        .filter_map(|(&id, e)| {
            let Element::Component(c) = e else { return None };
            let (forms, lines) = extent(m, c, &local(m, c));
            let forms = overlaps(forms, w, z);
            let lines = overlaps(lines, w, z);
            let marked = c.level == level && m.families.get(&c.family).is_some_and(|f| !f.symbols.is_empty());
            (forms || lines || marked).then(|| (id, Candidate { key: Arc::new(m.shape_key(c)), forms, lines }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Session;
    use serde_json::json;

    fn setup() -> Session {
        let mut s = Session::new();
        s.execute(
            "family",
            &json!({"name":"Box","types":{"A":{}},"options":{"work_plane_based":true,"always_vertical":false},
            "parameters":[{"name":"Height","value":600,"instance":true}],
            "forms":[{"profile":[[0,0],[600,0],[600,400],[0,400]],"to":"Height"}]}),
        )
        .unwrap();
        s
    }
    fn place(s: &mut Session, args: serde_json::Value) -> Id {
        let mut args = args;
        args["family"] = json!("Box");
        s.execute("component", &args).unwrap()["id"].as_u64().unwrap()
    }
    fn lookup(m: &Model, x: f64, y: f64) -> Candidates {
        let w = [P2(x - 1000.0, y - 1000.0), P2(x + 1000.0, y + 1000.0)];
        let z = [-10.0, 2000.0];
        let level = m.guid(100000);
        let found = candidates(m, w, z, level);
        assert_eq!(found, scan(m, w, z, level));
        found
    }
    fn stats(m: &Model) -> (usize, usize) {
        let slot = slot(m);
        let guard = slot.lock().unwrap();
        let index = guard.as_ref().unwrap();
        (index.refreshed, index.locals.len())
    }

    fn indexed_at(m: &Model, owner: Id, offset: P2) -> bool {
        let Some(Element::Component(c)) = m.elements.get(owner) else { panic!("component") };
        let point = c.at + offset;
        let margin = P2(5.0, 5.0);
        let window = [point - margin, point + margin];
        let heights = [-2000.0, 2000.0];
        let found = candidates(m, window, heights, c.level);
        assert_eq!(found, scan(m, window, heights, c.level));
        found.contains_key(&owner)
    }

    #[test]
    fn repeated_queries_share_one_build_and_edits_keep_only_live_shape_keys() {
        let mut s = setup();
        let a = place(&mut s, json!({"at":[0,0]}));
        let b = place(&mut s, json!({"at":[20000,0]}));
        let snapshot = Arc::clone(&s.model);
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|threads| {
            for x in [0.0, 20000.0] {
                let barrier = &barrier;
                let m = &snapshot;
                threads.spawn(move || {
                    barrier.wait();
                    assert_eq!(lookup(m, x, 0.0).len(), 1);
                });
            }
        });
        assert_eq!(stats(&snapshot), (2, 1));
        for h in 601..621 {
            s.execute("modify", &json!({"id":a,"params":{"Height":h}})).unwrap();
            assert!(lookup(&s.model, 0.0, 0.0).contains_key(&a));
            assert_eq!(stats(&s.model), (2 + h - 600, 2));
        }
        s.execute("undo", &json!({})).unwrap();
        assert!(lookup(&s.model, 0.0, 0.0).contains_key(&a));
        s.execute("redo", &json!({})).unwrap();
        assert!(lookup(&s.model, 20000.0, 0.0).contains_key(&b));
        assert!(lookup(&snapshot, 0.0, 0.0).contains_key(&a));
        assert_eq!(stats(&snapshot).1, 1);
    }

    #[test]
    fn indexed_rotated_pictures_and_picks_match_drawing_every_component() {
        let mut s = setup();
        for (x, y, angle) in [(0, 0, 0), (1400, 200, 20), (30000, 0, 0), (-1100, 1900, -40)] {
            place(&mut s, json!({"at":[x,y],"angle":angle}));
        }
        for (cx, cy, scale, angle) in [(0.0, 0.0, 0.3, 0.0), (800.0, 200.0, 0.2, 22.0), (30000.0, 0.0, 0.5, 135.0)] {
            let v = View { cx, cy, scale, angle, width: 240, height: 160 };
            let kept = crate::render::draw(&s.model, 100000, v);
            WITHOUT.set(true);
            let all = crate::render::draw(&s.model, 100000, v);
            WITHOUT.set(false);
            assert!(crate::render::png(&kept).unwrap() == crate::render::png(&all).unwrap());
            for y in (0..160).step_by(7) {
                for x in (0..240).step_by(7) {
                    let at = (x as f32, y as f32);
                    assert_eq!(kept.pick(at, 2.0), all.pick(at, 2.0));
                }
            }
        }
    }

    #[test]
    fn nested_model_line_index_keeps_local_shape_but_resolves_each_placement_and_height() {
        let mut s = Session::new();
        s.execute("family", &json!({"name":"Box","types":{"A":{}}})).unwrap();
        s.execute(
            "family",
            &json!({"name":"Box","nest":{"name":"Rail","definition":{"category":"generic","shared":true,
            "types":{"R":{}},"model_lines":[{"start":[0,0,0],"end":[800,0,0]}]}}}),
        )
        .unwrap();
        s.execute("family", &json!({"name":"Box","nested_instance":{"family":"Rail","type":"R","at":[7000,0],"offset":500,"angle":90}}))
            .unwrap();
        let a = place(&mut s, json!({"at":[0,0]}));
        let b = place(&mut s, json!({"at":[30000,0],"angle":180}));
        let level = s.model.guid(100000);
        for (host, x, y) in [(a, 7000., 400.), (b, 23000., -400.)] {
            let w = [P2(x - 80., y - 80.), P2(x + 80., y + 80.)];
            for (z, shown) in [([480., 520.], true), ([580., 620.], false)] {
                let found = candidates(&s.model, w, z, level);
                assert_eq!(found, scan(&s.model, w, z, level));
                assert_eq!(found.get(&host).is_some_and(|c| c.lines), shown);
                assert_eq!(found.len(), usize::from(shown));
            }
            let view = View { cx: x, cy: y, scale: 0.35, angle: 0., width: 240, height: 160 };
            let indexed = crate::render::draw(&s.model, level, view);
            WITHOUT.set(true);
            let all = crate::render::draw(&s.model, level, view);
            WITHOUT.set(false);
            let child = s.model.nested_in(s.model.guid(host))[0].0;
            assert_eq!(indexed.pick_all((120., 80.), 2.), [host, child]);
            assert_eq!(all.pick_all((120., 80.), 2.), [host, child]);
            assert!(crate::render::png(&indexed).unwrap() == crate::render::png(&all).unwrap());
        }
        assert_eq!(stats(&s.model).1, 1);
    }

    #[test]
    fn host_motion_type_changes_and_old_snapshots_relocate_a_component() {
        let mut s = setup();
        let wall = s.execute("wall", &json!({"points":[[0,0],[8000,0]]})).unwrap()["ids"][0].as_u64().unwrap();
        let c = place(&mut s, json!({"at":[2000,0,500],"host":{"face":{"element":wall,"face":"exterior"}}}));
        let old = Arc::clone(&s.model);
        assert!(lookup(&s.model, 2000.0, 0.0).contains_key(&c));
        s.execute("move", &json!({"ids":[wall],"by":[0,30000]})).unwrap();
        assert!(!lookup(&s.model, 2000.0, 0.0).contains_key(&c));
        assert!(lookup(&s.model, 2000.0, 30000.0).contains_key(&c));
        s.execute("type", &json!({"category":"wall","name":"Generic - 200mm","thickness":500})).unwrap();
        assert!(lookup(&s.model, 2000.0, 30000.0).contains_key(&c));
        assert!(lookup(&old, 2000.0, 0.0).contains_key(&c));
    }
    #[test]
    fn restoring_a_host_guid_under_a_different_id_refreshes_its_placements() {
        let mut s = setup();
        let wall = s.execute("wall", &json!({"points":[[0,0],[8000,0]]})).unwrap()["ids"][0].as_u64().unwrap();
        let owner = place(&mut s, json!({"at":[2000,0,500],"host":{"face":{"element":wall,"face":"exterior"}}}));
        // Only the host revision changes. The insertion point stays put, but the local
        // box follows the wall normal, stands upright without a wall, then turns again.
        let (original, upright, turned) = (P2(-300., 200.), P2(300., 200.), P2(-300., -200.));
        assert!(indexed_at(&s.model, owner, original));
        assert!(!indexed_at(&s.model, owner, upright));
        let m = s.model_mut();
        let guid = m.guid(wall);
        let Some(Element::Wall(mut moved)) = m.elements.remove(wall) else { panic!("wall") };
        assert!(indexed_at(m, owner, upright));
        assert!(!indexed_at(m, owner, original));
        moved.end = moved.start + P2(0., 8000.);
        m.elements.insert_as(wall + 10000, guid, Element::Wall(moved)).unwrap();
        assert!(indexed_at(m, owner, turned));
        assert!(!indexed_at(m, owner, upright));
    }

    #[test]
    fn a_reference_plane_edit_repositions_its_unchanged_component() {
        let mut s = setup();
        let plane = s.execute("reference_plane", &json!({"name":"Shelf","start":[0,0,0],"end":[10000,0,0],"up":[0,1,0]})).unwrap()["id"]
            .as_u64()
            .unwrap();
        let owner = place(&mut s, json!({"at":[2000,1000],"host":{"plane":"Shelf"}}));
        // A tilt about the x axis changes the 400 mm profile's y reach from
        // [0,400] to [-360,320], including the 600 mm extrusion along its new normal.
        let (level, tilted) = (P2(300., 380.), P2(300., -200.));
        assert!(indexed_at(&s.model, owner, level));
        assert!(!indexed_at(&s.model, owner, tilted));
        let Some(Element::RefPlane(p)) = s.model_mut().elements.get_mut(plane) else { panic!("reference plane") };
        p.up = [0.0, 0.8, 0.6];
        assert!(indexed_at(&s.model, owner, tilted));
        assert!(!indexed_at(&s.model, owner, level));
    }

    #[test]
    fn replacing_a_family_reindexes_the_new_generation_and_preserves_old_draws() {
        let mut s = setup();
        let owner = place(&mut s, json!({"at":[0,0]}));
        let old = Arc::clone(&s.model);
        assert!(lookup(&old, 0.0, 0.0).contains_key(&owner));
        for x in [10000, 20000, 30000, 40000, 50000] {
            let f: Family =
                serde_json::from_value(json!({"types":{"A":{}},"forms":[{"circle":{"centre":[x,0],"radius":300},"to":600}]})).unwrap();
            s.model_mut().families.insert("Box".into(), f);
            assert!(lookup(&s.model, f64::from(x), 0.0).contains_key(&owner));
            assert!(!lookup(&s.model, 0.0, 0.0).contains_key(&owner));
        }
        assert!(lookup(&old, 0.0, 0.0).contains_key(&owner));
        assert!(!lookup(&old, 50000.0, 0.0).contains_key(&owner));
    }
}
