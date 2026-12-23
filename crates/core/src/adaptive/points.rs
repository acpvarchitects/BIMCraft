//! A placed adaptive component's points in the project, as Revit's adaptive points of an instance: each a point with an id
//! and a GUID of its own ([`PointId`], a part of the library, as Revit gives each of them an ElementId and a UniqueId), kept one
//! for each point its family has after every command ([`keep`]); which of them a view shows ([`in_view`]) and the one a click
//! picks ([`pick`]); and `adaptive_host` ([`host`]), which puts one on a divided surface's node or frees it where it stands. A
//! point is its component and its number: its own id and GUID stand for that pair.
//!
//! A view shows them where its Visibility/Graphics shows Adaptive Points ([`CATEGORY`], off unless a view shows it), and a
//! selected instance's whatever it says, as Revit shows a selected instance's points; never those of an instance the view
//! hides, nor a link's. The window draws them over a view: no drawing's display list holds them, so a sheet, a PDF or a
//! picture never shows them. Detail: [adaptive families](../../../../docs/areas/adaptive-families.md#adaptive-points-in-a-project).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::divided::{self, PointHost};
use super::{Definition, Frame, Host, Operation, PointLook, Show};
use crate::engine::Session;
use crate::geom::P2;
use crate::graphics::Look;
use crate::ids::{Changed, FIRST_ID, Guid, Id, LINKED};
use crate::model::{Component, Element, Model, Section, TOL};
use crate::view3d::P3;

/// The category of adaptive points, as a view's Visibility/Graphics hides and shows it ([`crate::graphics::POINTS`]).
pub const CATEGORY: &str = "adaptivepoint";

/// What an adaptive point is among the library's parts ([`crate::library::Part`]).
pub const PART: &str = "adaptive point";

/// One of a placed adaptive component's points: its number in the family, and its own id and GUID (0 and nil until the
/// library's sync gives them, after the command that made it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PointId {
    pub number: u32,
    #[serde(default)]
    pub id: Id,
    #[serde(default)]
    pub guid: Guid,
}

impl crate::library::HasPart for PointId {
    fn ident(&mut self) -> (&mut Id, &mut Guid) {
        (&mut self.id, &mut self.guid)
    }
}

/// The numbers of definition `d`'s placement points, in order, each once.
pub fn numbers(d: &Definition) -> Vec<u32> {
    let mut out: Vec<u32> = d
        .nodes
        .iter()
        .filter_map(|n| match &n.operation {
            Operation::Point { host: Host::Adaptive { number, .. }, .. } => Some(*number),
            _ => None,
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// What each of definition `d`'s placement points shows, by its number.
fn looks(d: &Definition) -> BTreeMap<u32, PointLook> {
    d.nodes
        .iter()
        .filter_map(|n| match &n.operation {
            Operation::Point { host: Host::Adaptive { number, .. }, .. } => Some((*number, n.look())),
            _ => None,
        })
        .collect()
}

/// The points a component of a family whose points are `numbers` holds, of those it has: each it has kept, by its number,
/// with its id and GUID. An id no project gives, or a GUID that stands for an id, is taken away, for the sync to give anew.
fn wanted(numbers: &[u32], had: &[PointId]) -> Vec<PointId> {
    numbers
        .iter()
        .map(|&number| {
            let (id, guid) = had.iter().find(|p| p.number == number).map_or((0, Guid::default()), |p| (p.id, p.guid));
            let id = if (FIRST_ID..LINKED).contains(&id) { id } else { 0 };
            let guid = if guid.pending().is_some() { Guid::default() } else { guid };
            PointId { number, id, guid }
        })
        .collect()
}

/// After a command: each adaptive component holds one [`PointId`] for each point its family has, in number order, each with
/// the id and the GUID it had; a new one with none, for the library's sync, which runs next, to give. With what the command
/// changed to go by, only the components it changed are looked at; a change to a family changes the model's settings, and
/// then every component is.
pub(crate) fn keep(s: &mut Session, before: &Model, verified: bool) {
    let todo = unkept(&s.model, before, verified);
    if todo.is_empty() {
        return;
    }
    let m = s.model_mut();
    for (id, points) in todo {
        if let Some(Element::Component(c)) = m.elements.get_mut(id) {
            c.point_ids = points;
        }
    }
}

/// What [`keep`] changes: each component whose points aren't its family's, with those it is to hold.
fn unkept(m: &Model, before: &Model, verified: bool) -> Vec<(Id, Vec<PointId>)> {
    let mut families = HashMap::new();
    let mut out = Vec::new();
    match (verified, m.changed_since(before)) {
        (true, Changed::Ids(ids)) => {
            for id in ids {
                if let Some(Element::Component(c)) = m.elements.get(id) {
                    look_at(m, &mut families, id, c, &mut out);
                }
            }
        }
        _ => {
            for (id, e) in m.elements.iter() {
                if let Element::Component(c) = e {
                    look_at(m, &mut families, *id, c, &mut out);
                }
            }
        }
    }
    out
}

/// Component `id`, `c`, in `out` with the points it is to hold, where it holds others; `families` the points of each family
/// looked at so far.
fn look_at<'a>(m: &'a Model, families: &mut HashMap<&'a str, Vec<u32>>, id: Id, c: &'a Component, out: &mut Vec<(Id, Vec<PointId>)>) {
    let has = families
        .entry(c.family.as_str())
        .or_insert_with(|| m.families.get(&c.family).and_then(|f| f.adaptive.as_ref()).map(numbers).unwrap_or_default());
    let want = wanted(has, &c.point_ids);
    if want != c.point_ids {
        out.push((id, want));
    }
}

/// The adaptive component and the number of the adaptive point whose own id is `id` ([`PointId`]); none for what is no
/// adaptive point.
pub fn point_of(m: &Model, id: Id) -> Option<(Id, u32)> {
    let part = m.library.part(id).filter(|p| p.what == PART)?;
    let owner = m.elements.id(Guid::parse(&part.owner)?)?;
    let Some(Element::Component(c)) = m.elements.get(owner) else { return None };
    c.point_ids.get(part.index).filter(|p| p.id == id).map(|p| (owner, p.number))
}

/// [`point_of`] the point whose own GUID is `g`.
pub fn point_by_guid(m: &Model, g: Guid) -> Option<(Id, u32)> {
    point_of(m, m.library.part_by_guid(g)?.0)
}

/// An adaptive point a view shows ([`in_view`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// The adaptive component it is a point of.
    pub instance: Id,
    /// Its number in the family: 1, 2, …
    pub number: u32,
    /// Its own id and GUID ([`PointId`]): 0 and nil on a model no command has run on yet.
    pub id: Id,
    pub guid: Guid,
    /// Where it stands in the project, with its axes.
    pub frame: Frame,
    /// What it stands on and follows; none, it is free where it stands.
    pub host: Option<PointHost>,
    /// Whether its number is drawn by it, as its family's Show Placement Number says: Always; When Selected, while it or its
    /// component is selected; Never.
    pub numbered: bool,
    /// Whether it is selected itself, apart from its component.
    pub selected: bool,
}

/// Where a view sees adaptive points.
enum Reach {
    /// A sheet, a schedule, a legend: nowhere.
    Nowhere,
    /// A 3D view without a section box.
    Everywhere,
    /// A 3D view's section box, its min and max corners.
    Within(P3, P3),
    /// A plan: between its view depth and its top, inside its crop.
    Plan { bottom: f64, top: f64, crop: Option<crate::render::Crop> },
    /// A section or an elevation: from its near clip to its far clip past its line, along it within `span` (mm from its
    /// start) and between `heights`; either none, all of it that way, as an uncropped one's camera keeps all of it.
    Band { start: P2, along: P2, looking: P2, span: Option<[f64; 2]>, near: f64, depth: Option<f64>, heights: Option<[f64; 2]> },
}

impl Reach {
    /// What view `view` sees; none, the default 3D view.
    fn of(m: &Model, view: Option<Id>) -> Reach {
        let Some(view) = view else { return Reach::Everywhere };
        if m.plan_level(view).is_some() {
            let range = m.shown_range(view);
            return Reach::Plan { bottom: range.depth.min(range.bottom), top: range.top, crop: crate::render::Crop::of(m, view) };
        }
        // A section, an elevation, or a callout of one, which is cropped to its region.
        if let Some(v) = m.section_geometry(view) {
            return Reach::band(&v);
        }
        match m.elements.get(view) {
            Some(Element::View3D(_)) => m.section_box(view).map_or(Reach::Everywhere, |(lo, hi)| Reach::Within(lo, hi)),
            _ => Reach::Nowhere,
        }
    }

    /// What section or elevation `v` sees, as its camera keeps it ([`crate::render::section_camera`]): from its near clip to
    /// its far clip; cropped, from its start to its end and between its crop's heights; uncropped, all along its line and all
    /// the way up, as it shows anything it sees there.
    fn band(v: &Section) -> Reach {
        let d = v.end - v.start;
        Reach::Band {
            start: v.start,
            along: d.unit(),
            looking: v.looking(),
            span: v.crop.map(|_| [0.0, d.length()]),
            near: v.near.unwrap_or(0.0),
            depth: v.depth,
            heights: v.crop,
        }
    }

    /// Whether it sees point `p`.
    fn holds(&self, p: P3) -> bool {
        match self {
            Reach::Nowhere => false,
            Reach::Everywhere => true,
            Reach::Within(lo, hi) => (0..3).all(|k| p[k] >= lo[k] - TOL && p[k] <= hi[k] + TOL),
            Reach::Plan { bottom, top, crop } => {
                p[2] >= bottom - TOL && p[2] <= top + TOL && crop.as_ref().is_none_or(|c| c.inside(P2(p[0], p[1])))
            }
            Reach::Band { start, along, looking, span, near, depth, heights } => {
                let q = P2(p[0], p[1]) - *start;
                let (t, d) = (q.dot(*along), q.dot(*looking));
                span.is_none_or(|[a, b]| t >= a - TOL && t <= b + TOL)
                    && d >= near - TOL
                    && depth.is_none_or(|x| d <= x + TOL)
                    && heights.is_none_or(|[lo, hi]| p[2] >= lo - TOL && p[2] <= hi + TOL)
            }
        }
    }
}

/// The adaptive points view `view` shows (none: the default 3D view), with the elements of `selected` selected: every
/// adaptive component's where the view shows Adaptive Points, else only those of a component selected, or of one whose
/// point is ([`point_of`]), each of them all; never one the view hides, a link's, or one out of what the view sees (a plan
/// between its view depth and its top, inside its crop; a section or an elevation from its near clip to its far clip and,
/// cropped, from its start to its end and between its crop's heights, uncropped all along its line and all the way up; a
/// callout of one inside its region; a 3D view inside its section box). A sheet, a schedule or a legend shows none. In order of
/// the components, then of the points' numbers.
pub fn in_view(m: &Model, view: Option<Id>, selected: &BTreeSet<Id>) -> Vec<Shown> {
    let view = view.or_else(|| m.default_3d());
    let reach = Reach::of(m, view);
    if matches!(reach, Reach::Nowhere) {
        return Vec::new();
    }
    let every = view.and_then(|v| crate::graphics::graphics_of(m, v)).is_some_and(|g| !g.resolved(m).hides(CATEGORY));
    let look = match view {
        Some(v) => Look::of(m, v),
        None => Look::of_3d(m),
    };
    // The points selected themselves, and the components they are of: a component selected, or one of its points, shows
    // them all.
    let picked: BTreeSet<(Id, u32)> = selected.iter().filter_map(|id| point_of(m, *id)).collect();
    let mut active: BTreeSet<Id> =
        selected.iter().copied().filter(|id| matches!(m.elements.get(*id), Some(Element::Component(_)))).collect();
    active.extend(picked.iter().map(|(c, _)| *c));
    let candidates: Vec<Id> = if every {
        m.elements.iter().filter(|(_, e)| matches!(e, Element::Component(_))).map(|(id, _)| *id).collect()
    } else {
        active.iter().copied().collect()
    };
    let mut families: HashMap<&str, BTreeMap<u32, PointLook>> = HashMap::new();
    let mut out = Vec::new();
    for id in candidates {
        let Some(Element::Component(c)) = m.elements.get(id) else { continue };
        if crate::link::is_linked(id) || !look.shows(id) {
            continue;
        }
        let Some(d) = m.families.get(&c.family).and_then(|f| f.adaptive.as_ref()) else { continue };
        let (Some(placement), Ok(axes)) = (m.adaptive_placement(c), m.component_axes(c)) else { continue };
        let family = families.entry(c.family.as_str()).or_insert_with(|| looks(d));
        // The instance selected itself: a point of it selected shows them all, but numbers only itself.
        let on = selected.contains(&id);
        for (&number, local) in &placement.frames {
            // A frame of a number its family has no point of any more.
            let Some(point) = family.get(&number) else { continue };
            let Ok(frame) = local.from_local(axes, c.mirrored) else { continue };
            if !reach.holds(frame.origin) {
                continue;
            }
            let own = c.point_ids.iter().find(|p| p.number == number);
            let mine = picked.contains(&(id, number));
            out.push(Shown {
                instance: id,
                number,
                id: own.map_or(0, |p| p.id),
                guid: own.map_or_else(Guid::default, |p| p.guid),
                frame,
                host: placement.hosts.get(&number).copied(),
                numbered: match point.number {
                    Show::Always => true,
                    Show::WhenSelected => on || mine,
                    Show::Never => false,
                },
                selected: mine,
            });
        }
    }
    out
}

/// Which of `shown` a click at `at` picks, as its component and number: the nearest whose place `to_screen` puts within `reach`
/// of it, in the terms the click is in (a window's screen, a plan's own millimetres), the first of those as near. None where
/// none is.
pub fn pick(shown: &[Shown], at: [f64; 2], reach: f64, to_screen: impl Fn(P3) -> Option<[f64; 2]>) -> Option<(Id, u32)> {
    let mut best: Option<(f64, Id, u32)> = None;
    for p in shown {
        let Some([x, y]) = to_screen(p.frame.origin) else { continue };
        let d = (x - at[0]).hypot(y - at[1]);
        if d.is_finite() && d <= reach && best.is_none_or(|(b, ..)| d < b) {
            best = Some((d, p.instance, p.number));
        }
    }
    best.map(|(_, instance, number)| (instance, number))
}

/// `adaptive_host`: adaptive point `number` of a component put on a divided surface's node, or freed where it stands. Only its
/// host changes: [`divided::keep`] puts it on its node after the command, as it does whenever the node moves, and a point
/// freed keeps the frame it has. Its other points, and every point's id and GUID, stay as they are.
pub(crate) fn host(s: &mut Session, p: &Value) -> Result<Value, String> {
    use crate::commands::{bad, only};
    let c = "adaptive_host";
    only(c, p, &["id", "number", "host"])?;
    let m = &s.model;
    let given = p.get("id").ok_or_else(|| bad(c, "`id`, the adaptive component (or a point's own id), is required"))?;
    let g: Guid = serde_json::from_value(given.clone()).map_err(|_| bad(c, format!("{given} is not an element id or GUID")))?;
    let (id, number) = match (m.elements.id(g), p.get("number")) {
        (Some(id), Some(n)) => {
            let number = n
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| bad(c, format!("`number` is the number of one of its adaptive points, 1, 2, …, not {n}")))?;
            (id, number)
        }
        (Some(id), None) => return Err(bad(c, format!("`number`, which of {id}'s adaptive points, is required"))),
        (None, None) => match g.pending() {
            Some(own) => point_of(m, own),
            None => point_by_guid(m, g),
        }
        .ok_or_else(|| bad(c, format!("no element or adaptive point {g}")))?,
        (None, Some(_)) => return Err(bad(c, format!("no element {g}"))),
    };
    let Some(Element::Component(comp)) = m.elements.get(id) else { return Err(bad(c, format!("{id} is not a component"))) };
    let Some(d) = m.families.get(&comp.family).and_then(|f| f.adaptive.as_ref()) else {
        return Err(bad(c, format!("{id} is not of an adaptive family")));
    };
    let has = numbers(d);
    if !has.contains(&number) {
        let listed: Vec<String> = has.iter().map(u32::to_string).collect();
        return Err(bad(c, format!("{id} has no adaptive point {number}; its family's points are {}", listed.join(", "))));
    }
    if m.is_pinned(id) {
        return Err(bad(c, format!("{id} is pinned: `unpin` it first to put its points on another host")));
    }
    let host: Option<PointHost> = match p.get("host") {
        None => {
            return Err(bad(
                c,
                "`host` is required: {on: node, surface, u, v}, a node of a divided surface, or null to free the point where it stands",
            ));
        }
        Some(Value::Null) => None,
        Some(v) => {
            Some(serde_json::from_value(v.clone()).map_err(|e| bad(c, format!("`host` is {{on: node, surface, u, v}} or null: {e}")))?)
        }
    };
    // The surface by its GUID, though given by its id, so a host it has already is found the same.
    let host = host.map(|h| match h {
        PointHost::Node { surface, u, v } => PointHost::Node { surface: m.elements.guid(surface).unwrap_or(surface), u, v },
    });
    let Some(mut next) = m.adaptive_placement(comp) else { return Err(bad(c, format!("{id} is not of an adaptive family"))) };
    if next.hosts.get(&number).copied() == host {
        return Ok(json!({"id": id, "number": number, "host": host}));
    }
    match host {
        Some(h) => next.hosts.insert(number, h),
        None => next.hosts.remove(&number),
    };
    // What a captured context said the point stood on is what it stood on no more.
    next.bindings.remove(&number);
    divided::check_hosts(m, &format!("{c}: {id}"), &next)?;
    if let Some(Element::Component(comp)) = s.model_mut().elements.get_mut(id) {
        comp.adaptive = Some(next);
    }
    Ok(json!({"id": id, "number": number, "host": host}))
}
