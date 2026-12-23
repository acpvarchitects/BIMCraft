//! The one step every copy of project elements takes once its copies are in the model: what each copy points at re-pointed.
//! Copy (and Rotate's and Mirror's copies, `duplicate`) and the clipboard's Paste both make their copies their own way, then
//! hand this step the originals' GUIDs and their copies'. A relation between two elements both copied points at the copies;
//! one whose other end isn't copied keeps the original (a door stays in its wall, a wall stays attached to its roof, a room
//! keeps its connected floor, a join or Cut Geometry to what isn't copied stays), except what only makes sense of the one
//! element it was made of: a mass's mark ([`crate::massing`]) and an adaptive point on a divided surface's node are let go,
//! and a framing system keeps only the members copied with it.
//!
//! [`CopyOpts::keep_host`] off puts a copy of a component on a reference plane that isn't copied on the work plane instead
//! (or its level, with none). What can't leave its host (a door, a window, a curtain panel, a railing) keeps it, and so does
//! what is on a face.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::{Element, Guid, HostRef, Hosted, Id, Model};

/// How a copy treats what its originals are on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopyOpts {
    /// On (the default): a copy is on its original's host where that isn't copied. Off: a copy of a component on a reference
    /// plane that isn't copied goes onto `work_plane`, or stands on its level where none is given.
    pub keep_host: bool,
    /// The work plane a copy goes onto with `keep_host` off: a reference plane of the project, by GUID.
    pub work_plane: Option<Guid>,
}

impl Default for CopyOpts {
    fn default() -> CopyOpts {
        CopyOpts { keep_host: true, work_plane: None }
    }
}

/// What a copy made: the copies' ids, and how many constraints to what wasn't copied (a lock, EQ, Align's lock) no longer
/// held where the copies went and were dropped.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CopySet {
    pub ids: Vec<Id>,
    pub dropped: usize,
}

/// The relations of the copies `map` names (each original's GUID, and its copy's), re-pointed as the module says, with
/// `opts`. The copies are in `m` already; nothing else of `m` changes.
pub(crate) fn repoint(m: &mut Model, map: &BTreeMap<Guid, Guid>, opts: &CopyOpts) {
    let copies: BTreeSet<Guid> = map.values().copied().collect();
    let ids: Vec<Id> = copies.iter().filter_map(|g| m.elements.id(*g)).collect();
    for id in ids {
        let Some(mut e) = m.elements.get(id).cloned() else { continue };
        // Both ends copied: the copy's.
        e.refs_mut(&mut |g| {
            if let Some(to) = map.get(g) {
                *g = *to;
            }
        });
        // A mass's mark is of the element made from it: a copy of one whose mass isn't copied is an ordinary element.
        if let Some(params) = e.params_mut() {
            for key in [crate::massing::FLOOR, crate::massing::FACE] {
                let of_copy = params
                    .get(key)
                    .and_then(serde_json::Value::as_object)
                    .and_then(|o| crate::massing::mark(o, "mass"))
                    .is_some_and(|mass| copies.contains(&mass));
                if !of_copy {
                    params.remove(key);
                }
            }
        }
        match &mut e {
            // On a copied divided surface's node, a copy stands on the copy's; on its original's, it would stand on the
            // original's place, so it lets go of it.
            Element::Component(c) => {
                if let Some(a) = &mut c.adaptive {
                    a.hosts.retain(|_, h| copies.contains(&h.surface()));
                }
                if !opts.keep_host
                    && let Some(h) = c.host
                    && let HostRef::Plane(plane) = h.host
                    && !copies.contains(&plane)
                {
                    off_plane(m, c, h, opts.work_plane);
                }
            }
            // A system's members are those whose `system` names it: the copies of those copied with it.
            Element::FramingSystem(sys) => sys.members.retain(|g| copies.contains(g)),
            // One copied without its system is in none: the system's members are its own.
            Element::FramingMember(mb) if mb.system.is_some_and(|g| !copies.contains(&g)) => mb.system = None,
            _ => {}
        }
        m.elements.insert(id, e);
    }
}

/// Component `c`, on reference plane `h` (not copied), taken off it where the copy goes (`c.at`, which a host's place follows
/// only after the command): onto `work_plane` where one is given and is a plane of the project, else onto its level, at its
/// place and height.
fn off_plane(m: &Model, c: &mut crate::model::Component, h: Hosted, work_plane: Option<Guid>) {
    let at = [c.at.0, c.at.1, m.elevation(c.level) + c.offset];
    if let Some(wp) = work_plane.filter(|g| m.host_frame(&HostRef::Plane(*g)).is_some()) {
        let to = Hosted { host: HostRef::Plane(wp), uv: [0.0, 0.0], offset: h.offset };
        let to = m.host_uv(&to, at).map(|uv| Hosted { uv, ..to });
        if let Some(to) = to
            && let Some((at, offset)) = m.hosted_at(&to, c.level)
        {
            (c.host, c.at, c.offset) = (Some(to), at, offset);
            return;
        }
    }
    c.host = None;
}

/// The constrained dimensions among the copies `made` (a lock, EQ, Align's lock) kept only where they hold where the copies
/// went, as one to something that isn't copied may not: one that doesn't is dropped, and counted. One carried along unselected
/// (`carried`, by id) or an Align lock goes, taken out of `made`; one selected stays, measuring without its constraints. So
/// keeping the constraints after the command never moves an original to meet a copy, nor refuses the copy. How many it dropped.
pub(crate) fn settle(m: &mut Model, made: &mut Vec<Id>, carried: &BTreeSet<Id>) -> usize {
    let mut dropped = 0;
    let mut gone = BTreeSet::new();
    for &id in made.iter() {
        let Some(Element::Dimension(d)) = m.elements.get(id) else { continue };
        if crate::constraints::holds(m, d) {
            continue;
        }
        dropped += 1;
        if carried.contains(&id) || d.alignment {
            gone.insert(id);
        } else if let Some(Element::Dimension(d)) = m.elements.get_mut(id) {
            d.locked.clear();
            if d.equal {
                // It says its lengths again, rather than EQ.
                (d.equal, d.equality) = (false, false);
            }
        }
    }
    for id in &gone {
        m.elements.remove(*id);
    }
    made.retain(|id| !gone.contains(id));
    dropped
}

/// Whether `e` of `m`, a dimension, a tag or a spot that isn't selected, comes along with a copy of the elements `copied`
/// names (by GUID): a constrained dimension (a lock, EQ, Align's lock) measuring to one of them, a tag or a spot on one. What
/// is drawn in a section or an elevation stays: a copy moved in plan is elsewhere in it, or not in it at all. A tag on a
/// shared nested instance stays too, which is worked out anew for a copy of its host.
pub(crate) fn carried(m: &Model, e: &Element, copied: &BTreeSet<Guid>) -> bool {
    let in_section = |view: Guid| m.section_geometry(view).is_some();
    match e {
        Element::Dimension(d) => {
            crate::constraints::constrained(d) && !d.view.is_some_and(in_section) && d.refs.iter().any(|r| copied.contains(&r.target()))
        }
        Element::Tag(t) => copied.contains(&t.host) && !matches!(m.elements.get(t.host), Some(Element::Nested(_))),
        Element::Spot(s) => s.host.is_some_and(|h| copied.contains(&h)) && !in_section(s.view),
        _ => false,
    }
}

/// The original-to-copy map of a copy made element by element: each original's GUID in `from`, and its copy's in `to`.
pub(crate) fn map_of(from: &Model, to: &Model, pairs: impl IntoIterator<Item = (Id, Id)>) -> BTreeMap<Guid, Guid> {
    pairs.into_iter().filter_map(|(a, b)| Some((from.elements.guid(a)?, to.elements.guid(b)?))).collect()
}
