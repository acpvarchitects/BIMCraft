//! What a placing tool would make, before its click, as Revit draws it under the cursor so that a click is never made blind
//! [unverified]: an adaptive component stretched from the points clicked to the pointer, every point not clicked yet standing
//! at the pointer, and a loadable component standing where the click would stand it. Each is built as the click's command
//! builds it (`adaptive_place`, `component`) and never goes into the model: a plan draws it with [`crate::render::sketch`], a
//! 3D view draws it see-through from its [`ghost`]. A preview runs every frame, so what fails shows less (none, or nothing
//! to draw), never an error.

use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::adaptive::divided::{self, PointHost};
use crate::adaptive::{Frame, Host, MAX_NODES, Operation, Placement};
use crate::geom::P2;
use crate::model::{Component, Guid, Id, MAX_COORD, Model};
use crate::view3d::{P3, cross, dot, sub};

/// The most triangles a ghost holds: past them the rest is left out, as a preview is drawn every frame.
pub const MAX_TRIS: usize = 20_000;

/// An adaptive point of an instance being placed: where it is in the project, and the divided surface's node it stands on, if
/// any (the surface, its u and its v), as the window keeps the points clicked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub at: P3,
    pub node: Option<(Id, u32, u32)>,
}

/// What a 3D view draws of a component not made yet, in the project: its solids' triangles, and their edges where two faces
/// meet at an angle or one ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ghost {
    pub tris: Vec<[P3; 3]>,
    pub edges: Vec<[P3; 2]>,
}

fn finite(p: P3) -> bool {
    p.iter().all(|v| v.is_finite() && v.abs() <= MAX_COORD)
}

/// The component the `component` command stands on `level` at `at`, before its offset: what both previews build on.
fn standing(family: &str, type_name: &str, level: Guid, at: P2, angle: f64) -> Component {
    Component {
        tilt: None,
        adaptive: None,
        family: family.into(),
        type_name: type_name.into(),
        level,
        at,
        angle,
        offset: 0.0,
        mirrored: false,
        params: BTreeMap::new(),
        host: None,
        panel: None,
        face_paint: Vec::new(),
        void_cuts: Vec::new(),
        project_turn: 0.0,
    }
}

/// The adaptive component `adaptive_place` would make of `family`'s type `type_name` on `level` (none, the lowest), its points
/// `clicked` in their order and every point after them at `pointer`: what the Component tool shows stretching with the mouse.
/// None for a family that is unknown or not adaptive, a type it hasn't, a point that isn't finite or is out of range, a node
/// that isn't one, or a model with no levels.
pub fn adaptive(m: &Model, family: &str, type_name: &str, level: Option<Id>, clicked: &[Point], pointer: Point) -> Option<Component> {
    let f = m.families.get(family)?;
    let d = f.adaptive.as_ref()?;
    if !f.types.contains_key(type_name) {
        return None;
    }
    // As many points as the window asks clicks for (one less than `Definition::next_number`).
    let count = d
        .nodes
        .iter()
        .filter_map(|n| match &n.operation {
            Operation::Point { host: Host::Adaptive { number, .. }, .. } => Some(*number),
            _ => None,
        })
        .max()
        .filter(|n| (1..=MAX_NODES as u32).contains(n))?;
    let mut world = Placement::default();
    for n in 1..=count {
        let p = clicked.get(n as usize - 1).copied().unwrap_or(pointer);
        if !finite(p.at) {
            return None;
        }
        world.frames.insert(n, Frame::at(p.at));
        if let Some((surface, u, v)) = p.node {
            world.hosts.insert(n, PointHost::Node { surface: m.guid(surface), u, v });
        }
    }
    // As `adaptive_place`: a point on a node stands where the node is; the instance at its first point, on its level at no
    // offset (`Model::placed_by_points`), unturned; its frames the project's, held in its own axes.
    let built = catch_unwind(AssertUnwindSafe(|| {
        divided::place(m, &mut world).ok()?;
        let first = world.frames.values().next()?.origin;
        let level = match level {
            Some(l) => m.plan_level(l)?,
            None => m.levels().first()?.0,
        };
        let mut c = standing(family, type_name, m.guid(level), P2(first[0], first[1]), 0.0);
        c.adaptive = Some(world.into_local(m.component_axes(&c).ok()?, c.mirrored).ok()?);
        Some(c)
    }));
    built.ok().flatten()
}

/// The component the `component` command would make of `family`'s type `type_name` on `level` at `at`, `offset` up from it
/// (none: where the command stands it, its Default Elevation, or 0 for a work plane-based or adaptive family), turned `angle`
/// degrees: the Component tool's click on a level or on a face of one. None for an unknown family or type, or numbers that
/// aren't finite or are out of range.
pub fn component(m: &Model, family: &str, type_name: &str, level: Id, at: P2, offset: Option<f64>, angle: f64) -> Option<Component> {
    let f = m.families.get(family)?;
    let fine = |v: f64| v.is_finite() && v.abs() <= MAX_COORD;
    if !f.types.contains_key(type_name) || !(fine(at.0) && fine(at.1) && fine(angle) && offset.is_none_or(fine)) {
        return None;
    }
    let mut c = standing(family, type_name, m.guid(m.plan_level(level)?), at, angle);
    c.offset = match offset {
        Some(o) => o,
        None if f.work_plane_based || m.placed_by_points(&c) => 0.0,
        None => f.default_elevation,
    };
    Some(c)
}

/// Component `c` as it would stand, for a 3D view to draw see-through: its solids' triangles in the project (at most
/// [`MAX_TRIS`]; those that aren't finite or have no area left out) and their edges. Empty for one that doesn't build.
pub fn ghost(m: &Model, c: &Component) -> Ghost {
    if !m.families.get(&c.family).is_some_and(|f| f.types.contains_key(&c.type_name)) {
        return Ghost::default();
    }
    // A preview is built of whatever the pointer gives: a shape that can't be built shows nothing.
    let Ok(pieces) = catch_unwind(AssertUnwindSafe(|| m.component_pieces(c))) else { return Ghost::default() };
    let tris: Vec<[P3; 3]> = pieces
        .into_iter()
        .flat_map(|piece| piece.tris)
        .filter(|t| t.iter().all(|p| finite(*p)) && dot(normal(t), normal(t)) > 0.0)
        .take(MAX_TRIS)
        .collect();
    let edges = folds(&tris);
    Ghost { tris, edges }
}

fn normal(t: &[P3; 3]) -> P3 {
    cross(sub(t[1], t[0]), sub(t[2], t[0]))
}

/// A corner of a triangle in microns: corners that round alike are one.
type Corner = [i64; 3];

/// A side triangles share: its ends as the first of them has it, and the normal of each triangle that has it.
type Side = (P3, P3, Vec<P3>);

/// The edges of triangles `tris` a picture of them draws: where one ends (a side no other triangle has), and where two meet
/// at more than 20 degrees, so a box shows its twelve edges and none across its faces. Corners a micron apart are one.
fn folds(tris: &[[P3; 3]]) -> Vec<[P3; 2]> {
    let key = |p: P3| -> Corner { p.map(|v| (v * 1e3).round() as i64) };
    let mut sides: HashMap<(Corner, Corner), Side> = HashMap::new();
    let mut order = Vec::new();
    for t in tris {
        let n = normal(t);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (ka, kb) = (key(a), key(b));
            if ka == kb {
                continue;
            }
            let id = if ka < kb { (ka, kb) } else { (kb, ka) };
            let side = sides.entry(id).or_insert_with(|| {
                order.push(id);
                (a, b, Vec::new())
            });
            side.2.push(n);
        }
    }
    // Two faces turning less than 20 degrees from each other are one surface.
    let flat = 20f64.to_radians().cos();
    let unit = |n: P3| {
        let l = dot(n, n).sqrt();
        n.map(|v| v / l)
    };
    order
        .into_iter()
        .filter_map(|id| {
            let (a, b, normals) = sides.get(&id)?;
            let fold = match normals.as_slice() {
                [one, other] => dot(unit(*one), unit(*other)) < flat,
                _ => true,
            };
            fold.then_some([*a, *b])
        })
        .collect()
}
