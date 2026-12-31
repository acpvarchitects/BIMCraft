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

use crate::dims::DimString;
use crate::model::{Component, DimKind, Dimension, Element, Guid, HostRef, Hosted, Id, Lock, Model, SegmentText};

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

/// What a copy made: the copies' ids, those among them that came along unselected ([`carried`]), and how many constraints (a
/// lock, EQ, Align's lock) no longer held where the copies went and were dropped.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CopySet {
    pub ids: Vec<Id>,
    pub along: Vec<Id>,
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
fn off_plane(m: &Model, c: &mut Component, h: Hosted, work_plane: Option<Guid>) {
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

/// What [`settle`] needs to know of the dimension a copied one was copied from.
#[derive(Clone, Debug, Default)]
pub(crate) struct CopiedFrom {
    /// Its references, by their places in its list, in the order of its stations: which two a lock is between. A copy's stations
    /// may be in another order (mirrored, or among references that weren't copied).
    order: Vec<usize>,
    /// Whether it came along unselected ([`carried`]).
    carried: bool,
}

impl CopiedFrom {
    pub(crate) fn new(from: &Model, d: &Dimension, carried: bool) -> CopiedFrom {
        CopiedFrom { order: order(from, d), carried }
    }
}

/// Dimension `d`'s references, by their places in its list, in the order of its stations; none of one that has no segments.
fn order(m: &Model, d: &Dimension) -> Vec<usize> {
    if !matches!(d.kind, DimKind::Aligned | DimKind::Linear) {
        return Vec::new();
    }
    m.stations(d).1.iter().filter_map(|(_, _, r)| d.refs.iter().position(|x| x == r)).collect()
}

/// `m` with the copies `made` where the engine puts them after the command: the walls in a curtain wall's cells in their
/// cells, and components on their hosts. What a constraint among them is judged by.
fn as_they_end(m: &Model, made: &[Id]) -> Model {
    let mut m = m.clone();
    if crate::curtain::out_of_date(&m) {
        crate::curtain::sync(&mut m);
    }
    let on: Vec<(Id, Component)> = made
        .iter()
        .filter_map(|id| match m.elements.get(*id) {
            Some(Element::Component(c)) => Some((*id, m.onto_host(c)?.0)),
            _ => None,
        })
        .collect();
    m.settle(on);
    m
}

/// The dimensions among the copies `made`, each with what it was copied from (`dims`, by the copy's id), their constraints and
/// their segments' own texts put on the segments between the same two references as the original's, whatever order the copy
/// has them in. A lock, EQ or an Align lock is kept only where it holds where the copies end up: another is dropped, and
/// counted. One carried along unselected that holds nothing any more goes, taken out of `made`, as an Align lock does; one
/// selected stays, measuring. A lock between two references neither of which is a copy (`copies`) is the original's own: one
/// carried along doesn't hold it again. So keeping the constraints after the command never moves an original to meet a copy,
/// nor refuses the copy. How many it dropped.
pub(crate) fn settle(m: &mut Model, made: &mut Vec<Id>, copies: &BTreeSet<Guid>, dims: &BTreeMap<Id, CopiedFrom>) -> usize {
    if dims.is_empty() {
        return 0;
    }
    let constrained = |id: &Id| matches!(m.elements.get(*id), Some(Element::Dimension(d)) if crate::constraints::constrained(d));
    let seen = if dims.keys().any(constrained) { as_they_end(m, made) } else { m.clone() };
    let mut dropped = 0;
    let mut gone = BTreeSet::new();
    for (&id, was) in dims {
        let Some(Element::Dimension(old)) = seen.elements.get(id) else { continue };
        let mut d = old.clone();
        let now = order(&seen, &d);
        // The segment of the copy between the two stations the original has at `i` and `j`, where they are next to each other.
        let place = |i: usize| was.order.get(i).and_then(|r| now.iter().position(|x| x == r));
        let segment = |i: usize| match (place(i), place(i + 1)) {
            (Some(a), Some(b)) if a.abs_diff(b) == 1 => Some(a.min(b)),
            _ => None,
        };
        // A text is its segment's; an ordinate's, its witness line's; a baseline's, that of the one it is measured to.
        let string = seen.dimension_type(&d).string;
        if now != was.order && now.len() == was.order.len() {
            d.texts = std::mem::take(&mut d.texts)
                .into_iter()
                .filter_map(|x| {
                    let to = match string {
                        DimString::Continuous => segment(x.segment),
                        DimString::Baseline => place(x.segment + 1).and_then(|k| k.checked_sub(1)),
                        DimString::Ordinate => place(x.segment),
                    };
                    Some(SegmentText { segment: to?, ..x })
                })
                .collect();
            d.texts.sort_by_key(|x| x.segment);
        }
        if crate::constraints::constrained(&d) {
            let at: Vec<f64> = seen.stations(&d).1.iter().map(|x| x.0).collect();
            let copied = |i: usize| was.order.get(i).and_then(|r| d.refs.get(*r)).is_some_and(|r| copies.contains(&r.target()));
            let mut lost = 0;
            let mut locked = Vec::new();
            for l in &d.locked {
                let of_copy = copied(l.segment) || copied(l.segment + 1);
                if was.carried && !d.equal && !of_copy {
                    continue;
                }
                let to = segment(l.segment).filter(|s| match (at.get(*s), at.get(*s + 1)) {
                    (Some(a), Some(b)) => (b - a - l.length).abs() <= crate::constraints::SLACK,
                    _ => false,
                });
                match to {
                    Some(segment) => locked.push(Lock { segment, ..*l }),
                    None => lost += usize::from(of_copy),
                }
            }
            locked.sort_by_key(|l| l.segment);
            let kept = locked.len();
            d.locked = locked;
            // An equal one is one constraint, its locks part of it.
            if d.equal && (lost > 0 || !crate::constraints::holds(&seen, &d)) {
                d.locked.clear();
                // It says its lengths again, rather than EQ.
                (d.equal, d.equality) = (false, false);
                dropped += 1;
            } else if !crate::constraints::holds(&seen, &d) {
                d.locked.clear();
                dropped += lost + kept;
            } else {
                dropped += lost;
            }
            if (was.carried || d.alignment) && !crate::constraints::constrained(&d) {
                gone.insert(id);
                continue;
            }
        }
        if d != *old {
            m.elements.insert(id, Element::Dimension(d));
        }
    }
    for id in &gone {
        m.elements.remove(*id);
    }
    made.retain(|id| !gone.contains(id));
    dropped
}

/// Whether `e` of `m`, a dimension, a tag or a spot that isn't selected, comes along with a copy of the elements `copied`
/// names (by GUID): a dimension whose constraint (a lock, EQ, Align's lock) is of one of them, not only of others in its string; a tag or a spot on one. What
/// is drawn in a section or an elevation stays: a copy moved in plan is elsewhere in it, or not in it at all. A tag on a
/// shared nested instance stays too, which is worked out anew for a copy of its host.
pub(crate) fn carried(m: &Model, e: &Element, copied: &BTreeSet<Guid>) -> bool {
    let in_section = |view: Guid| m.section_geometry(view).is_some();
    match e {
        Element::Dimension(d) => {
            crate::constraints::constrained(d)
                && !d.view.is_some_and(in_section)
                && crate::constraints::held(m, d).iter().any(|r| copied.contains(&r.target()))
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
