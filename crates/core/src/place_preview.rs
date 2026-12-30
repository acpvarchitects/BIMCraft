//! What a placing tool would make, before its click, as Revit draws it under the cursor so that a click is never made blind
//! [unverified]: an adaptive component stretched from the points clicked to the pointer, every point not clicked yet standing
//! at the pointer, and a loadable component standing where the click would stand it. Each is built as the click's command
//! builds it (`adaptive_place` here, [`crate::component_of`] for `component`) and never goes into the model: a plan draws it
//! with [`crate::render::sketch_with`], a 3D view draws it see-through from its [`ghost`]. What a component is built of is kept
//! apart from where it stands ([`Shape`]), so a preview following the pointer builds a family once and only places it. A preview
//! runs every frame, so what fails shows less (none, or nothing to draw), never an error.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::adaptive::divided::{self, PointHost};
use crate::adaptive::{Frame, MAX_NODES, Placement};
use crate::family::Piece;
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

/// The adaptive component `adaptive_place` stands on `level` at `at`, unturned, before its points are put in it.
fn standing(family: &str, type_name: &str, level: Guid, at: P2) -> Component {
    Component {
        tilt: None,
        adaptive: None,
        family: family.into(),
        type_name: type_name.into(),
        level,
        at,
        angle: 0.0,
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
/// `clicked` in their order and every point after them at `pointer`: what the Component tool shows stretching with the mouse,
/// before the first click too (every point at the pointer: a one-point family stands there whole). None for a family that is
/// unknown or not adaptive, a type it hasn't, a point that isn't finite or is out of range, a node that isn't one, or a model
/// with no levels.
pub fn adaptive(m: &Model, family: &str, type_name: &str, level: Option<Id>, clicked: &[Point], pointer: Point) -> Option<Component> {
    let f = m.families.get(family)?;
    let d = f.adaptive.as_ref()?;
    if !f.types.contains_key(type_name) {
        return None;
    }
    // As many points as the window asks clicks for.
    let count = d.next_number().checked_sub(1).filter(|n| (1..=MAX_NODES as u32).contains(n))?;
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
        let mut c = standing(family, type_name, m.guid(level), P2(first[0], first[1]));
        c.adaptive = Some(world.into_local(m.component_axes(&c).ok()?, c.mirrored).ok()?);
        Some(c)
    }));
    built.ok().flatten()
}

/// What a component's ghost and sketch are built of, before they are placed: its solids in its own axes, and of their
/// triangles (at most [`MAX_TRIS`], those that aren't finite or have no area left out) the ghost's and their creases
/// ([`crate::family::sketch::creases`]). A move, a turn, another level or offset leaves it as it is ([`Shape::fits`]), so a
/// preview following the pointer builds a family once and only places it ([`Shape::ghost`], [`Shape::pieces`]); an adaptive
/// one's points are what it is built of, so it is built again as they move.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    /// What it was built from (`Model::shape_key`): none, built of nothing.
    key: Option<crate::component_geometry::Key>,
    pieces: Vec<Piece>,
    local: Ghost,
}

impl Shape {
    /// Component `c`'s shape, as model `m` builds it: empty for one that doesn't build, or of a family or a type `m` hasn't.
    pub fn of(m: &Model, c: &Component) -> Shape {
        let key = Some(m.shape_key(c));
        if !m.families.get(&c.family).is_some_and(|f| f.types.contains_key(&c.type_name)) {
            return Shape { key, ..Shape::default() };
        }
        // A preview is built of whatever the pointer gives: a shape that can't be built shows nothing.
        let pieces = catch_unwind(AssertUnwindSafe(|| m.component_local_pieces(c))).unwrap_or_default();
        let tris: Vec<[P3; 3]> = pieces
            .iter()
            .flat_map(|piece| piece.tris.iter().copied())
            .filter(|t| t.iter().all(|p| finite(*p)) && dot(normal(t), normal(t)) > 0.0)
            .take(MAX_TRIS)
            .collect();
        let edges = crate::family::sketch::creases(&tris).into_iter().map(|(a, b)| [a, b]).collect();
        Shape { key, pieces, local: Ghost { tris, edges } }
    }

    /// Whether it is component `c`'s shape: built of what `c` is built of, wherever `c` stands. Only in the model it was built
    /// in: a family edited is another shape under the same key.
    pub fn fits(&self, m: &Model, c: &Component) -> bool {
        c.void_cuts.is_empty() && self.key.as_ref() == Some(&m.shape_key(c))
    }

    /// Component `c` as a 3D view draws it see-through: this shape placed where `c` stands ([`Model::component_placement`]),
    /// what isn't finite there left out.
    pub fn ghost(&self, m: &Model, c: &Component) -> Ghost {
        let placed = m.component_placement(c);
        let tris = self.local.tris.iter().map(|t| t.map(|p| placed.place(p))).filter(|t| t.iter().all(|p| finite(*p))).collect();
        let edges = self.local.edges.iter().map(|e| e.map(|p| placed.place(p))).filter(|e| e.iter().all(|p| finite(*p))).collect();
        Ghost { tris, edges }
    }

    /// Component `c`'s solids in the model, as [`Model::component_pieces`] places them: this shape where `c` stands, what a
    /// plan sketches ([`crate::render::sketch_with`]).
    pub fn pieces(&self, m: &Model, c: &Component) -> Vec<Piece> {
        let placed = m.component_placement(c);
        self.pieces.iter().map(|piece| placed.piece(piece)).collect()
    }
}

/// Component `c` as it would stand, for a 3D view to draw see-through: its solids' triangles in the project (at most
/// [`MAX_TRIS`]; those that aren't finite or have no area left out) and their creases. Empty for one that doesn't build.
pub fn ghost(m: &Model, c: &Component) -> Ghost {
    Shape::of(m, c).ghost(m, c)
}

fn normal(t: &[P3; 3]) -> P3 {
    cross(sub(t[1], t[0]), sub(t[2], t[0]))
}
