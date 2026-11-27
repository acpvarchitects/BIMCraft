//! Shared nested instances as elements of their own (T6b), as Revit makes them: each component whose family places an
//! instance of a shared nested family (`family/nested.rs`, `Family::shared_instances`) exposes that instance in the project
//! as a [`NestedElement`], which Tab selects inside its host in a plan, schedules list among the components, a tag names,
//! and IFC writes as an element of its own, aggregated into its host's.
//!
//! It stays derived from its host: nothing of it is in a file. After every command and when a file is read,
//! [`Model::sync_nested`] makes one for each shared nested instance of each component, keeps the ones there are, brings
//! what they say of their host up to date and takes away the ones whose instance is gone (and the tags on them). Its GUID is
//! worked out from its host's and the nested instances' (`guid_of`), so a tag or a selection that holds it finds it again
//! after the file is saved and opened; its id, as any element's coming in from a file, may be another then. Its geometry is
//! its host's pieces that say they are its (`Piece::nested`), placed where its host stands: the host draws it in plans,
//! sections and 3D, so it is in every view as before, and it is selected apart only where the view lets it be picked.
//! An instance of a nested family that isn't shared stays part of its host and nothing more.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::family::Piece;
use crate::ids::{Guid, Id};
use crate::model::{Component, Element, Model};

type P3 = [f64; 3];

/// What [`Model::sync_nested`] changes: the nested elements to make, to bring up to date and to take away, and the tags on
/// those taken away.
#[derive(Debug, Default)]
pub struct NestedChanges {
    made: Vec<(Guid, NestedElement)>,
    changed: Vec<(Guid, NestedElement)>,
    stale: Vec<Guid>,
    tags: Vec<Guid>,
}

/// A shared nested instance of component `host`, an element of its own (T6b). `path` names the nested instances from the
/// host's family down to it, by their GUIDs; the rest is worked out from the host and kept up to date by
/// [`Model::sync_nested`]: its family and type, the host's level, and its family's axes in the model (`origin`, `axes`; a
/// mirrored host gives it left-handed ones). Never written to a file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NestedElement {
    pub host: Guid,
    pub path: Vec<Guid>,
    pub family: String,
    #[serde(rename = "type")]
    pub type_name: String,
    pub level: Guid,
    pub origin: P3,
    pub axes: [P3; 3],
    /// Its host's phases and design option (`Phase Created`, `Phase Demolished`, `Design Option`), as its own.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, serde_json::Value>,
    /// Its family's plan marks in the model, where its host stands upright and it on a level plane: what a plan picks it by
    /// when its family is of symbols alone.
    #[serde(skip)]
    pub marks: Vec<crate::family::Mark>,
}

/// The GUID of the element shared nested instance `path` of component `host` is: the same for the same two, whatever
/// the element's id, so what holds it finds it after the file is saved and read again.
pub fn guid_of(host: Guid, path: &[Guid]) -> Guid {
    let mix = crate::model::mix;
    let mut hi = 0x7436_6273_6e65_7374;
    let mut lo = path.len() as u64;
    for guid in std::iter::once(&host).chain(path) {
        let value = guid.as_u128();
        hi = mix(hi ^ (value >> 64) as u64 ^ lo.rotate_left(17));
        lo = mix(lo ^ value as u64 ^ hi.rotate_left(29));
    }
    Guid::seeded(hi, lo)
}

/// Older development builds XOR-folded each 128-bit GUID to 64 bits. Only read their references.
fn folded_guid(host: Guid, path: &[Guid]) -> Guid {
    let fold = |g: Guid| {
        let x = g.as_u128();
        (x >> 64) as u64 ^ x as u64
    };
    let seed = path.iter().fold(crate::model::mix(fold(host) ^ 0x7436_6273_6e65_7374), |s, g| crate::model::mix(s ^ fold(*g)));
    Guid::seeded(seed, path.len() as u64)
}

impl Model {
    fn has_shared_children(&self) -> bool {
        self.families.values().any(|f| f.nested.iter().any(|n| n.family.shared))
    }

    /// The shared nested instances of component `c` (whose GUID is `host`), as the elements they are, worked out from it.
    pub fn nested_of(&self, host: Guid, c: &Component) -> Vec<NestedElement> {
        let Some(f) = self.families.get(&c.family) else { return Vec::new() };
        if !f.nested.iter().any(|n| n.family.shared) {
            return Vec::new();
        }
        let Ok(values) = f.values(&c.type_name, &c.params) else { return Vec::new() };
        let placed = self.component_placement(c);
        let flip = |p: P3| [p[0], if c.mirrored { -p[1] } else { p[1] }, p[2]];
        let [a, b, z] = placed.axes;
        let turn = |p: P3| -> P3 { std::array::from_fn(|i| p[0] * a[i] + p[1] * b[i] + p[2] * z[i]) };
        let plan = |q: crate::geom::P2| {
            let w = placed.place(flip([q.0, q.1, 0.0]));
            crate::geom::P2(w[0], w[1])
        };
        let params: BTreeMap<String, serde_json::Value> = c
            .params
            .iter()
            .filter(|(k, _)| matches!(k.as_str(), crate::phasing::CREATED | crate::phasing::DEMOLISHED | crate::phasing::OPTION))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        f.shared_instances(&values)
            .into_iter()
            .map(|s| NestedElement {
                host,
                origin: placed.place(flip(s.origin)),
                axes: s.axes.map(|v| turn(flip(v))),
                marks: if placed.upright { s.marks.iter().map(|m| m.map(plan)).collect() } else { Vec::new() },
                path: s.path,
                family: s.family,
                type_name: s.type_name,
                level: c.level,
                params: params.clone(),
            })
            .collect()
    }

    /// Restore references written by the fork before every bit of a nested path contributed to its GUID.
    /// If two paths had the same old GUID, the fork exposed the last one it visited.
    pub(crate) fn restore_folded_nested_refs(&mut self) {
        use std::collections::BTreeSet;

        if !self.has_shared_children() {
            return;
        }
        let missing: BTreeSet<_> = self
            .elements
            .values()
            .flat_map(Element::refs)
            .chain(self.pinned.iter().copied())
            .filter(|g| !self.elements.contains_key(*g))
            .collect();
        if missing.is_empty() {
            return;
        }
        let mut renamed = BTreeMap::new();
        for (_, host, e) in self.elements.with_guids() {
            let Element::Component(c) = e else { continue };
            for n in self.nested_of(host, c) {
                let old = folded_guid(host, &n.path);
                if missing.contains(&old) {
                    renamed.insert(old, guid_of(host, &n.path));
                }
            }
        }
        if renamed.is_empty() {
            return;
        }
        let changed: Vec<_> =
            self.elements.iter().filter(|(_, e)| e.refs().iter().any(|g| renamed.contains_key(g))).map(|(id, _)| *id).collect();
        for id in changed {
            if let Some(e) = self.elements.get_mut(id) {
                e.refs_mut(&mut |g| {
                    if let Some(new) = renamed.get(g) {
                        *g = *new;
                    }
                });
            }
        }
        for (old, new) in renamed {
            if self.pinned.remove(&old) {
                self.pinned.insert(new);
            }
        }
    }

    /// Each component's shared nested instances made elements of their own, as they are now: one made for each that has
    /// none, those there are brought up to date, and those whose instance is gone taken away with the tags on them. Whether
    /// anything changed.
    pub fn sync_nested(&mut self) -> bool {
        match self.nested_changes(None) {
            Some(c) => {
                self.apply_nested(c);
                true
            }
            None => false,
        }
    }

    /// What [`Model::sync_nested`] would change; none where the elements are as their hosts make them. It reads the model only,
    /// so a command that changed nothing of it isn't made to look as if it had.
    pub(crate) fn nested_changes(&self, before: Option<&Model>) -> Option<NestedChanges> {
        let any_shared = self.has_shared_children();
        if !any_shared && before.is_some_and(|m| m.families.same_allocation(&self.families) || !m.has_shared_children()) {
            return None;
        }
        let mut want: BTreeMap<Guid, NestedElement> = BTreeMap::new();
        if any_shared {
            for (_, guid, e) in self.elements.with_guids() {
                if let Element::Component(c) = e {
                    for n in self.nested_of(guid, c) {
                        want.insert(guid_of(guid, &n.path), n);
                    }
                }
            }
        }
        let mut c = NestedChanges::default();
        for (_, guid, e) in self.elements.with_guids() {
            let Element::Nested(n) = e else { continue };
            match want.remove(&guid) {
                Some(w) if w == *n => {}
                Some(w) => c.changed.push((guid, w)),
                None => c.stale.push(guid),
            }
        }
        c.made = want.into_iter().collect();
        if !c.stale.is_empty() {
            let gone: std::collections::BTreeSet<Guid> = c.stale.iter().copied().collect();
            c.tags = self
                .elements
                .with_guids()
                .filter(|(_, _, e)| matches!(e, Element::Tag(t) if gone.contains(&t.host)))
                .map(|(_, g, _)| g)
                .collect();
        }
        (!(c.stale.is_empty() && c.changed.is_empty() && c.made.is_empty())).then_some(c)
    }

    /// `c` done: what [`Model::nested_changes`] found.
    pub fn apply_nested(&mut self, c: NestedChanges) {
        for g in c.stale.iter().chain(&c.tags) {
            self.elements.remove(*g);
            self.pinned.remove(g);
        }
        for (g, n) in c.changed {
            if let Some(e) = self.elements.get_mut(g) {
                *e = Element::Nested(n);
            }
        }
        for (g, n) in c.made {
            let id = self.fresh_id();
            // A GUID made from others' can't be one of theirs but by a collision of 128 bits; were it, it is left out.
            let _ = self.elements.insert_as(id, g, Element::Nested(n));
        }
    }

    /// The elements of component `host`'s shared nested instances, by id, with the paths that name them.
    pub fn nested_in(&self, host: Guid) -> Vec<(Id, &[Guid])> {
        self.lookup()
            .referrers(&host)
            .filter_map(|id| match self.elements.get(id) {
                Some(Element::Nested(n)) if n.host == host => Some((id, n.path.as_slice())),
                _ => None,
            })
            .collect()
    }

    /// Resolve a shared path for this placement only. An absorbed line, or an opening with
    /// no separate project element for its nested instances, belongs to its top-level host.
    pub(crate) fn line_owner(&self, host: Id, path: &[Guid]) -> Id {
        if path.is_empty() {
            return host;
        }
        let guid = self.guid(host);
        self.elements
            .id(guid_of(guid, path))
            .filter(|id| matches!(self.elements.get(*id), Some(Element::Nested(n)) if n.host == guid && n.path == path))
            .unwrap_or(host)
    }

    /// Each of component `host`'s shared nested instances as a view through `project` (a model point to its pixel there, none
    /// where it can't be seen) sees it: the outline round each of its own solids' corners. What a section, an elevation and
    /// the 3D view pick it by after its host, and outline it with, as a plan does by `render::NestedPick`.
    pub fn nested_seen(&self, host: Id, project: &dyn Fn(P3) -> Option<(f32, f32)>) -> Vec<crate::render::NestedPick> {
        self.nested_seen_in(host, &crate::graphics::Look::default(), project, &|[a, b]| Some([project(a)?, project(b)?]))
    }

    /// Shared-child picks with the view's visibility and segment clipping. The caller supplies
    /// the same section box, near plane and pixel scale that draw the line.
    pub fn nested_seen_in(
        &self,
        host: Id,
        look: &crate::graphics::Look,
        project: &dyn Fn(P3) -> Option<(f32, f32)>,
        project_line: &dyn Fn([P3; 2]) -> Option<[(f32, f32); 2]>,
    ) -> Vec<crate::render::NestedPick> {
        if !look.shows(host) {
            return Vec::new();
        }
        let Some(guid) = self.elements.guid(host) else { return Vec::new() };
        let Some(Element::Component(c)) = self.elements.get(host) else { return Vec::new() };
        if !self.families.get(&c.family).is_some_and(|f| f.nested.iter().any(|n| n.family.shared)) {
            return Vec::new();
        }
        let shared = self.nested_in(guid);
        if shared.is_empty() {
            return Vec::new();
        }
        let pieces = self.component_pieces(c);
        let mut drawn = std::collections::BTreeMap::<Id, Vec<Vec<(f32, f32)>>>::new();
        for line in self.placed_model_lines(c).iter().filter(|l| !l.nested.is_empty()) {
            let stroke = crate::view3d::Stroke::of_line(self, host, line);
            if stroke.element != host
                && stroke.color(look).is_some()
                && let Some(ends) = project_line(stroke.ends)
            {
                drawn.entry(stroke.element).or_default().push(ends.to_vec());
            }
        }
        shared
            .into_iter()
            .filter(|(id, _)| look.shows(*id))
            .filter_map(|(id, path)| {
                let rings: Vec<Vec<(f32, f32)>> = pieces
                    .iter()
                    .filter(|p| p.nested == path)
                    .filter_map(|p| {
                        let seen: Option<Vec<crate::geom::P2>> = p
                            .tris
                            .iter()
                            .flatten()
                            .map(|q| project(*q).map(|(x, y)| crate::geom::P2(f64::from(x), f64::from(y))))
                            .collect();
                        let hull = crate::geom::hull(seen?);
                        (hull.len() > 2).then(|| hull.iter().map(|q| (q.0 as f32, q.1 as f32)).collect())
                    })
                    .collect();
                let lines = drawn.remove(&id).unwrap_or_default();
                (!rings.is_empty() || !lines.is_empty()).then_some(crate::render::NestedPick { id, host, depth: path.len(), rings, lines })
            })
            .collect()
    }

    /// Nested element `n`'s solids in the model: those of its host's that are its own, placed where the host stands. A
    /// shared instance nested inside it is an element of its own, so its pieces aren't among these.
    pub fn nested_pieces(&self, n: &NestedElement) -> Vec<Piece> {
        let Some(Element::Component(c)) = self.elements.get(n.host) else { return Vec::new() };
        self.component_pieces(c).into_iter().filter(|p| p.nested == n.path).collect()
    }

    /// The element of the shared nested instance nested element `n` is nested in, where it is nested in one (three levels
    /// down and deeper): the one its host and its path less its last make. None for one its host's family places itself.
    pub fn nested_parent(&self, n: &NestedElement) -> Option<Id> {
        let (_, up) = n.path.split_last()?;
        if up.is_empty() {
            return None;
        }
        let id = self.elements.id(guid_of(n.host, up))?;
        matches!(self.elements.get(id), Some(Element::Nested(_))).then_some(id)
    }

    /// Nested element `n`'s host component, where it is one.
    pub fn nested_host(&self, n: &NestedElement) -> Option<&Component> {
        match self.elements.get(n.host) {
            Some(Element::Component(c)) => Some(c),
            _ => None,
        }
    }
}
