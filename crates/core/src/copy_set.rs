//! The one step every copy of project elements takes once its copies are in the model: what each copy points at re-pointed.
//! Copy (and Rotate's and Mirror's copies, `duplicate`) and the clipboard's Paste both make their copies their own way, then
//! hand this step the originals' GUIDs and their copies'. A relation between two elements both copied points at the copies;
//! one whose other end isn't copied keeps the original (a door stays in its wall, a wall stays attached to its roof, a room
//! keeps its connected floor, a join or Cut Geometry to what isn't copied stays), except what only makes sense of the one
//! element it was made of: a mass's mark ([`crate::massing`]) and an adaptive point on a divided surface's node are let go,
//! and a framing system keeps only the members copied with it.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::{Element, Guid, Id, Model};

/// The relations of the copies `map` names (each original's GUID, and its copy's), re-pointed as the module says. The
/// copies are in `m` already; nothing else of `m` changes.
pub(crate) fn repoint(m: &mut Model, map: &BTreeMap<Guid, Guid>) {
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

/// The original-to-copy map of a copy made element by element: each original's GUID in `from`, and its copy's in `to`.
pub(crate) fn map_of(from: &Model, to: &Model, pairs: impl IntoIterator<Item = (Id, Id)>) -> BTreeMap<Guid, Guid> {
    pairs.into_iter().filter_map(|(a, b)| Some((from.elements.guid(a)?, to.elements.guid(b)?))).collect()
}
