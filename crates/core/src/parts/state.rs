//! What a part is now: its layer, its solid and what it measures, worked out from its host as the host stands, and
//! whether its recipe still applies. Nothing here is stored, so nothing here goes stale.

use serde_json::{Map, Value, json};

use super::solid::{self, Facing, Prism};
use super::{BuildingPart, Heritage, Source};
use crate::geom::{self, P2};
use crate::model::{Ceiling, Element, Function, Id, Key, Layer, Model, Variable};
use crate::view3d::P3;
use crate::walls::shape::Shaper;
use crate::walls::{self, Axis, Plane};

/// What a part is, as its host stands: found again each time it is asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct PartState {
    /// The layer it is, where it is one: its place in its host's type, counting from zero, and what the layer does.
    pub layer: Option<(usize, Function)>,
    /// What it is made of: its own material, else its layer's, else the material of its host's structure; empty for none.
    pub material: String,
    /// How thick it is, mm: its layer, or all of its host; none for a component, which has no thickness to name.
    pub thickness: Option<f64>,
    /// The area of its main face, mm², net of openings and holes ([`Model::part_quantities`]); none for a component.
    pub net_area: Option<f64>,
    /// How much it holds, mm³: its solid's volume.
    pub net_volume: f64,
    /// Why its recipe no longer applies to its host, and what to do about it; none while it does. In conflict, it has
    /// no solid: its area and volume are 0.
    pub conflict: Option<String>,
}

/// An element's own coordinates ([`Model::element_frame`]): its origin in the model, and its x, level and of length one. Its
/// y is its x turned a quarter counter-clockwise, its z the model's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HostFrame {
    pub origin: P3,
    pub x: P2,
}

impl HostFrame {
    /// A model point in its coordinates.
    pub fn local(&self, p: P3) -> P3 {
        let d = [p[0] - self.origin[0], p[1] - self.origin[1], p[2] - self.origin[2]];
        self.turned(d, -1.0)
    }

    /// A point in its coordinates, in the model.
    pub fn model(&self, q: P3) -> P3 {
        let d = self.turned(q, 1.0);
        [d[0] + self.origin[0], d[1] + self.origin[1], d[2] + self.origin[2]]
    }

    /// Direction `d` turned by its x (`way` 1) or back (`way` -1).
    fn turned(&self, d: P3, way: f64) -> P3 {
        let (c, s) = (self.x.0, self.x.1 * way);
        [d[0] * c - d[1] * s, d[0] * s + d[1] * c, d[2]]
    }

    /// A division given in the model, in its coordinates.
    pub fn local_recipe(&self, r: &crate::divide::Recipe) -> crate::divide::Recipe {
        r.moved(&|p| self.local(p), &|d| self.turned(d, -1.0))
    }

    /// A division in its coordinates, in the model.
    pub fn model_recipe(&self, r: &crate::divide::Recipe) -> crate::divide::Recipe {
        r.moved(&|p| self.model(p), &|d| self.turned(d, 1.0))
    }
}

/// The parts an export writes, each with its solid: those not excluded whose recipe applies, and that were divided
/// from none an export leaves out.
pub fn exported(m: &Model) -> std::collections::BTreeMap<Id, Vec<[P3; 3]>> {
    let mut out = std::collections::BTreeMap::new();
    for (&id, e) in &m.elements {
        if let Element::Part(p) = e
            && !p.excluded
            && let Ok(tris) = m.part_solid(p)
        {
            out.insert(id, tris);
        }
    }
    // What was divided from a part left out is left out with it, down to the last division.
    loop {
        let orphans: Vec<Id> = out
            .keys()
            .copied()
            .filter(|id| match m.elements.get(*id) {
                Some(Element::Part(p)) => p.parent.is_some_and(|g| !m.elements.id(g).is_some_and(|parent| out.contains_key(&parent))),
                _ => false,
            })
            .collect();
        if orphans.is_empty() {
            return out;
        }
        for id in orphans {
            out.remove(&id);
        }
    }
}

/// A part's solid before it is triangles: prisms side by side, or the triangles a family's forms are.
enum Shape {
    Prisms(Vec<Prism>, Facing),
    Mesh(Vec<[P3; 3]>),
}

/// A part's solid, and the way its main face looks.
struct Made {
    tris: Vec<[P3; 3]>,
    facing: Option<Facing>,
}

impl Model {
    /// The parts of element `host`, in order of id: those made straight from it, and those divided from them.
    pub fn parts_of(&self, host: impl Key) -> Vec<Id> {
        let Some(guid) = self.elements.guid(host) else { return Vec::new() };
        let mut ids: Vec<Id> = self
            .lookup()
            .referrers(&guid)
            .filter(|id| matches!(self.elements.get(*id), Some(Element::Part(p)) if p.host == guid))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// The layers of the type element `e` is of, a wall's from its exterior in, the others' from the top down, with the
    /// type's category and name: none for what has no layered type (a component), empty for a type without layers.
    fn host_layers<'a>(&'a self, e: &'a Element) -> Option<(&'static str, &'a str, &'a [Layer])> {
        let (cat, name) = match e {
            Element::Wall(w) => ("wall", w.type_name.as_str()),
            Element::Floor(f) => ("floor", f.type_name.as_str()),
            Element::Roof(r) => ("roof", r.type_name.as_str()),
            Element::Ceiling(c) => ("ceiling", c.type_name.as_str()),
            _ => return None,
        };
        Some((cat, name, self.type_layers(cat, name)))
    }

    /// The parts divided from part `id`, in order of id: it is the sum of them, so where they are counted or exported
    /// it is not.
    pub fn part_divisions(&self, id: impl Key) -> Vec<Id> {
        let Some(guid) = self.elements.guid(id) else { return Vec::new() };
        let mut ids: Vec<Id> = self
            .lookup()
            .referrers(&guid)
            .filter(|other| matches!(self.elements.get(*other), Some(Element::Part(p)) if p.parent == Some(guid)))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// The layer part `p` is of, in its host's type as it is now: its place there, counting from zero, and the layer. None
    /// for a part of all of its host. An error, which says what to fix, when the recipe no longer applies: the host's type
    /// has no layer of that GUID (the type was swapped, or lost the layer), or the host is of a kind with no layers.
    pub fn part_layer(&self, p: &BuildingPart) -> Result<Option<(usize, &Layer)>, String> {
        let host = self.elements.get(p.host).ok_or("the element it is a part of is gone: delete it")?;
        let Source::Layer(guid) = p.source else { return Ok(None) };
        let who = format!("{} {}", host.category(), self.shown(p.host));
        let Some((cat, name, layers)) = self.host_layers(host) else {
            return Err(format!(
                "it is a layer, and {who} has no layers: make it all of the {} (`part` with `layer: null`), or delete it",
                host.category()
            ));
        };
        // What to do keeps what was said of it: it is told which layer it is now.
        let say = format!("say which layer of that type it is now (`part` with `layer`, null for all of the {})", host.category());
        match layers.iter().enumerate().find(|(_, l)| l.guid == guid) {
            Some(found) => Ok(Some(found)),
            // Where the layer is now, if the project still has it: in the type the host was of.
            None => match self.library.parts().find(|(_, part)| part.guid == guid) {
                Some((_, part)) => Err(format!(
                    "it is {}, and {who} is of {cat} type `{name}` now, which has no such layer: {say}, give the {} its type back, or delete it",
                    part.name(),
                    host.category()
                )),
                None => Err(format!("the layer it was made of is gone from {cat} type `{name}`, which {who} is of: {say}, or delete it")),
            },
        }
    }

    /// What part `p` is made of: its own material, else its layer's; a part of all of its host, the material of the
    /// host's structure (its type's first structure layer with one, else its thickest with one). None where none is said.
    pub fn part_material<'a>(&'a self, p: &'a BuildingPart) -> Option<&'a str> {
        if let Some(own) = p.material.as_deref() {
            return Some(own);
        }
        let named = |l: &&Layer| !l.material.trim().is_empty();
        let of_layer = match self.part_layer(p).ok()? {
            Some((_, l)) => Some(l).filter(named),
            None => {
                let (_, _, layers) = self.host_layers(self.elements.get(p.host)?)?;
                let structure = layers.iter().filter(named).find(|l| l.function == Function::Structure);
                structure.or_else(|| layers.iter().filter(named).max_by(|a, b| a.thickness.total_cmp(&b.thickness)))
            }
        };
        of_layer.map(|l| l.material.as_str())
    }

    /// How thick part `p` is, mm: its layer's thickness, or all of its host's (a wall's across, a floor's, a roof's or a
    /// ceiling's from top to underside, as its type says). None for a component, or a part in conflict.
    pub fn part_thickness(&self, p: &BuildingPart) -> Option<f64> {
        if let Some((_, l)) = self.part_layer(p).ok()? {
            return Some(l.thickness);
        }
        let t = &self.types;
        match self.elements.get(p.host)? {
            Element::Wall(w) => Some(self.thickness(w)),
            Element::Floor(f) => t.floor.get(&f.type_name).map(|x| x.thickness),
            Element::Roof(r) => t.roof.get(&r.type_name).map(|x| x.thickness),
            Element::Ceiling(c) => t.ceiling.get(&c.type_name).map(|x| x.thickness),
            _ => None,
        }
    }

    /// Part `p`'s solid as its host stands: a closed surface of triangles in model coordinates (millimetres, x east, y
    /// north, z up; not its host's own axes), each triangle counter-clockwise seen from outside, so its normal points out
    /// of the solid. Every edge of a triangle is another's the other way round ([`solid::closed`]), and nothing lies
    /// inside: what `csg::subtract` takes, and what a division of the part starts from.
    ///
    /// A wall's part is its layer between the layer's two faces (all of the wall for [`Source::Whole`]), with the ends
    /// its joins give the wall (mitred, butted or square), its top and base where what it is attached to puts them, and
    /// its doors and windows cut through. A floor's, a roof's or a ceiling's is its layer between its two planes, less
    /// its openings and the shafts through it; over a variable layer the layers above follow a shaped top and those below
    /// stay level. A component's is its family's forms, as they are placed.
    ///
    /// An error when the part is in conflict ([`Model::part_layer`]) or has nothing to it (a layer of no thickness), which
    /// says what to fix. A part that was divided from another holds no cuts of its own yet: it is all of its source.
    pub fn part_solid(&self, p: &BuildingPart) -> Result<Vec<[P3; 3]>, String> {
        self.part_shape(p).map(|made| made.tris)
    }

    /// The prisms part `p`'s solid is made of, side by side, never overlapping, each ring counter-clockwise or clockwise
    /// in plan as its host gives it: what [`Model::part_solid`] closes into one surface. None for a component's part,
    /// which is triangles from the start, for a piece of a division, and for a part of a wall with a shaped face or cut by a
    /// family's voids. For what divides a part in plan, where a prism is easier to cut than a mesh.
    pub fn part_prisms(&self, p: &BuildingPart) -> Result<Option<Vec<Prism>>, String> {
        if p.piece.is_some() {
            return Ok(None);
        }
        Ok(match self.part_recipe(p)? {
            Shape::Prisms(..) if self.part_is_mesh(p) => None,
            Shape::Prisms(prisms, _) => Some(prisms),
            Shape::Mesh(_) => None,
        })
    }

    /// Part `p`'s net volume, mm³, and the net area of its main face, mm² (none for a component, which has no layer to
    /// have a face of): what a bill of quantities for the works reads.
    ///
    /// Both are measured on its solid ([`Model::part_solid`]), so whatever shapes the solid is in them: the host's
    /// joins, its doors and windows, its openings and shafts, and once parts are divided, their cuts, gaps and offsets.
    /// The volume is the solid's. The area is that of the solid's faces that lie in the plane of the layer's own face
    /// and look the way it does: for a wall's part the face toward the wall's exterior side (its elevation, less the
    /// doors and windows), for a floor's, a roof's or a ceiling's part its top (less the openings and shafts; a sloped
    /// one's measured along its slope).
    pub fn part_quantities(&self, p: &BuildingPart) -> Result<(Option<f64>, f64), String> {
        let Made { tris, facing } = self.part_shape(p)?;
        let shaper = self.elements.id(p.host).and_then(|id| self.wall_shaper(id));
        let area = facing.map(|f| match &shaper {
            Some(shaper) => solid::facing_bent(&tris, &f, |q| shaper.unbent(q), |q, way| shaper.looks(q, way)),
            None => solid::facing(&tris, &f),
        });
        Ok((area, solid::volume(&tris)))
    }

    /// The way part `p`'s main face looks: what [`solid::facing`] takes the area of on its solid, or on a division of
    /// it. None for a component's part.
    pub fn part_facing(&self, p: &BuildingPart) -> Result<Option<Facing>, String> {
        if p.piece.is_some() {
            return self.part_shape(p).map(|made| made.facing);
        }
        Ok(match self.part_recipe(p)? {
            Shape::Prisms(_, facing) => Some(facing),
            Shape::Mesh(_) => None,
        })
    }

    /// Why part `p`'s recipe no longer applies to its host, and what to do about it; none while it applies. A part
    /// divided from one in conflict is in conflict with it, and so is a part of all of an element that has parts of its
    /// layers too: the two would be counted twice.
    pub fn part_conflict(&self, p: &BuildingPart) -> Option<String> {
        self.part_shape(p).err()
    }

    /// What part `id` is now; none when `id` is no part.
    pub fn part_state(&self, id: impl Key) -> Option<PartState> {
        let Some(Element::Part(p)) = self.elements.get(id) else { return None };
        let layer = self.part_layer(p).ok().flatten().map(|(k, l)| (k, l.function));
        let material = self.part_material(p).unwrap_or_default().to_string();
        let thickness = self.part_thickness(p);
        Some(match self.part_quantities(p) {
            Ok((net_area, net_volume)) => PartState { layer, material, thickness, net_area, net_volume, conflict: None },
            Err(conflict) => PartState { layer, material, thickness, net_area: None, net_volume: 0.0, conflict: Some(conflict) },
        })
    }

    /// Part `p`'s solid and the way its main face looks. Of a shaped wall, or one ending on a shaped wall's face, the solid
    /// follows those faces: its prisms closed into one surface, then bent as the wall's own solid is, so the variable layer
    /// takes the change and the others keep their thickness.
    fn part_shape(&self, p: &BuildingPart) -> Result<Made, String> {
        if let Some(key) = &p.piece {
            return self.piece_shape(p, key);
        }
        let recipe = self.part_recipe(p)?;
        let (tris, facing) = match recipe {
            Shape::Prisms(_, facing) if self.part_is_mesh(p) => (self.bent_part(p)?, Some(facing)),
            Shape::Prisms(prisms, facing) => (solid::mesh(&prisms), Some(facing)),
            Shape::Mesh(tris) => (tris, None),
        };
        if tris.is_empty() {
            let host = self.elements.get(p.host).map_or("element", Element::category);
            return Err(format!("there is nothing of it: {host} {} has no solid there; exclude it or delete it", self.shown(p.host)));
        }
        Ok(Made { tris, facing })
    }

    /// Element `host`'s own coordinates, which a part's division is kept in: where it starts, at its level's elevation,
    /// and the way it sets off, level. A wall's from its start toward its end; a floor's, a roof's or a ceiling's from
    /// the first corner of its outline along its first side; a component's from where it stands, the way it is turned.
    /// None for what has no such place (a wall of no length), or isn't there.
    pub fn element_frame(&self, host: impl Key) -> Option<HostFrame> {
        let e = self.elements.get(host)?;
        let (at, x, level) = match e {
            Element::Wall(w) => (w.start, w.end - w.start, w.level),
            Element::Floor(f) => (*f.boundary.first()?, *f.boundary.get(1)? - *f.boundary.first()?, f.level),
            Element::Roof(r) => (*r.boundary.first()?, *r.boundary.get(1)? - *r.boundary.first()?, r.level),
            Element::Ceiling(c) => (*c.boundary.first()?, *c.boundary.get(1)? - *c.boundary.first()?, c.level),
            Element::Component(c) => {
                let (sin, cos) = c.angle.to_radians().sin_cos();
                (c.at, P2(cos, sin), c.level)
            }
            _ => return None,
        };
        let length = x.length();
        (length > crate::model::TOL && length.is_finite() && at.0.is_finite() && at.1.is_finite())
            .then(|| HostFrame { origin: [at.0, at.1, self.elevation(level)], x: P2(x.0 / length, x.1 / length) })
    }

    /// Resolve project levels just before cutting. Ordinary planes already use the coordinates of the input mesh.
    pub(crate) fn resolve_cut_levels<'r>(
        &self,
        recipe: &'r crate::divide::Recipe,
        origin_z: f64,
    ) -> Result<std::borrow::Cow<'r, crate::divide::Recipe>, String> {
        use crate::divide::Cut;
        let mut resolved = std::borrow::Cow::Borrowed(recipe);
        for (i, division) in recipe.cuts.iter().enumerate() {
            if let Cut::Level(guid) = division.cut {
                let level = self.level(guid).ok_or_else(|| format!("cut {i}: {} is not a project level", self.shown(guid)))?;
                resolved.to_mut().cuts[i].cut = Cut::Plane { point: [0.0, 0.0, level.elevation - origin_z], normal: [0.0, 0.0, 1.0] };
            }
        }
        Ok(resolved)
    }

    /// What part `p`'s division makes of `solid`, its solid in the model: the pieces in its host's own coordinates, with
    /// the cuts and offsets that no longer meet it left out and listed. An error for a part that isn't divided, or whose
    /// division can't be made at all.
    pub fn part_division(&self, p: &BuildingPart, solid: &[[P3; 3]]) -> Result<crate::divide::Outcome, String> {
        let recipe = p.division.as_ref().ok_or("it isn't divided")?;
        let frame = self.element_frame(p.host).ok_or("its host has no place to keep its division in")?;
        let local: Vec<[P3; 3]> = solid.iter().map(|t| t.map(|q| frame.local(q))).collect();
        let resolved = self.resolve_cut_levels(recipe, frame.origin[2])?;
        crate::divide::regenerate(&local, &resolved).map_err(|e| e.to_string())
    }

    /// Part `p`, the piece `key` of its parent's division: its solid, brought back to the model, and the way its parent's
    /// main face looks.
    fn piece_shape(&self, p: &BuildingPart, key: &crate::divide::PieceKey) -> Result<Made, String> {
        let g = p.parent.ok_or("it is a piece of a division with no part divided")?;
        let Some(Element::Part(parent)) = self.elements.get(g) else {
            return Err(format!("the part it was divided from, {}, is gone: delete it", self.shown(g)));
        };
        let who = self.shown(g);
        let made = self.part_shape(parent).map_err(|e| format!("part {who}, which it was divided from, is in conflict: {e}"))?;
        let outcome = self.part_division(parent, &made.tris).map_err(|e| format!("part {who}'s division can't be made: {e}"))?;
        let piece = outcome.piece(key).ok_or_else(|| {
            format!("part {who}'s division no longer makes its piece, {key}: divide part {who} again (`divide_parts`), or delete this one")
        })?;
        let frame = self.element_frame(p.host).ok_or("its host has no place to keep its division in")?;
        Ok(Made { tris: piece.mesh.iter().map(|t| t.map(|q| frame.model(q))).collect(), ..made })
    }

    /// The solid of part `p` of a wall that bends or that voids cut: the whole wall's, or its layer's.
    fn bent_part(&self, p: &BuildingPart) -> Result<Vec<[P3; 3]>, String> {
        let Some(id) = self.elements.id(p.host) else { return Ok(Vec::new()) };
        let layer = self.part_layer(p)?;
        let bent = self.wall_apart(id);
        let Some((k, _)) = layer else { return Ok(bent.whole.clone()) };
        bent.layers.as_ref().map(|layers| layers.get(k).cloned().unwrap_or_default()).map_err(Clone::clone)
    }

    /// Wall `id`'s solid and its layers', bent with it if it bends: what its parts are made of, whether or not it has any.
    pub(crate) fn wall_apart(&self, id: Id) -> std::sync::Arc<super::bent::Bent> {
        self.derived.bent_parts.get(self, id, || self.wall_shaper(id))
    }

    /// What bends wall `id`, if it bends ([`Model::wall_bends`]).
    pub(crate) fn wall_shaper(&self, id: Id) -> Option<Shaper> {
        self.wall_bends(id).then(|| walls::shaper(self, id, None, &|_| true)).flatten()
    }

    /// Whether part `p`'s solid is triangles, no prisms: its wall bends ([`Model::part_bends`]), or a family's voids cut it.
    pub(crate) fn part_is_mesh(&self, p: &BuildingPart) -> bool {
        self.part_bends(p) || self.part_is_voided(p)
    }

    /// Whether voids of a door's or a window's family, or of a component on its face, cut part `p`'s wall in their own shape.
    fn part_is_voided(&self, p: &BuildingPart) -> bool {
        let wall = self.elements.id(p.host).filter(|id| self.wall(*id).is_some());
        wall.is_some_and(|id| !walls::host_voids_in(self, id, None).is_empty())
    }

    /// Whether part `p`'s wall is shaped, or ends on the face of one that is, so that the part's solid is bent with it and is
    /// no longer prisms.
    pub(crate) fn part_bends(&self, p: &BuildingPart) -> bool {
        self.elements.id(p.host).is_some_and(|id| self.wall_bends(id))
    }

    /// Whether `id` is a wall that is shaped, or ends on the face of one that is ([`Model::part_bends`]).
    pub(crate) fn wall_bends(&self, id: Id) -> bool {
        let Some(w) = self.wall(id) else { return false };
        if !w.shape.is_empty() {
            return true;
        }
        if !walls::any_shaped(self) {
            return false;
        }
        // Only the face touched by the cap matters. Avoid triangulating a survey point field
        // just to find out whether that face has been edited.
        [false, true].into_iter().any(|at_end| {
            let (_, _, on) = walls::cap_info(self, id, at_end, None, &|_| true);
            on.is_some_and(|(other, exterior)| {
                self.wall(other).is_some_and(|other| if exterior { other.shape.exterior.is_some() } else { other.shape.interior.is_some() })
            })
        })
    }

    /// Whether part `p`'s wall bends with a shaped face while it leans or joins a leaning wall: its ends then move two ways
    /// at once, which a part's solid can't follow.
    pub(crate) fn part_bends_and_leans(&self, p: &BuildingPart) -> bool {
        self.part_bends(p) && self.elements.id(p.host).is_some_and(|id| walls::slant::lofted(self, id, None))
    }

    /// What part `p` is of its host, as prisms or triangles: its recipe followed, or why it can't be.
    fn part_recipe(&self, p: &BuildingPart) -> Result<Shape, String> {
        // What it was divided from must hold, up to the part made straight from the host.
        let mut up = p.parent;
        let mut depth = 0;
        while let Some(g) = up {
            let Some(Element::Part(parent)) = self.elements.get(g) else {
                return Err(format!("the part it was divided from, {}, is gone: delete it", self.shown(g)));
            };
            if let Err(e) = self.part_layer(parent) {
                return Err(format!("part {}, which it was divided from, is in conflict: {e}", self.shown(g)));
            }
            depth += 1;
            if depth > super::MAX_DEPTH {
                return Err("it is divided from parts too deep to follow".into());
            }
            up = parent.parent;
        }
        let layer = self.part_layer(p)?;
        if let Some((k, l)) = layer
            && l.thickness <= 0.0
        {
            return Err(format!("layer {} of its type has no thickness, so there is nothing of it: exclude it or delete it", k + 1));
        }
        let host = self.elements.get(p.host).ok_or("the element it is a part of is gone: delete it")?;
        let id = self.elements.id(p.host).unwrap_or_default();
        // All of an element that has parts of its layers too would be counted twice with them.
        if p.parent.is_none() && p.source.is_whole() {
            let layered: Vec<String> = self
                .parts_of(id)
                .into_iter()
                .filter(|other| {
                    matches!(self.elements.get(*other), Some(Element::Part(o)) if o.parent.is_none()
                        && self.part_layer(o).is_ok_and(|l| l.is_some_and(|(_, l)| l.thickness > 0.0)))
                })
                .map(|other| other.to_string())
                .collect();
            if !layered.is_empty() {
                return Err(format!(
                    "it is all of {} {id}, which has parts of its layers too ({}), and would be counted twice with them: delete it, \
                     or them",
                    host.category(),
                    layered.join(", ")
                ));
            }
        }
        if self.part_bends_and_leans(p) {
            return Err(format!(
                "wall {id} has a shaped face or ends on one, and leans or joins a leaning wall: parts can't follow both. Reset the \
                 face's shape (`reset_wall_shape`) or make the walls upright"
            ));
        }
        let k = layer.map(|(k, _)| k);
        Ok(match host {
            Element::Wall(w) => {
                let axis = Axis::of(w);
                // Measured on its own side: a layer inside the structure on the interior face, any other on the exterior.
                let inside = k.is_some_and(|k| interior(self.type_layers("wall", &w.type_name), k));
                let facing = match axis.arc() {
                    // Its exterior side is to its left: turning left, toward the arc's centre.
                    Some((centre, _, _, sweep)) => Facing::Round { centre, inward: (sweep > 0.0) != inside },
                    None => {
                        let out = axis.tangent(0.0).perp() * if inside { -1.0 } else { 1.0 };
                        Facing::Along(vec![[out.0, out.1, 0.0]])
                    }
                };
                let prisms = walls::prisms(self, id, true);
                let prisms = self.wall_layer(id, &prisms, k);
                Shape::Prisms(prisms, facing)
            }
            Element::Floor(f) => {
                self.slab_shape(self.floor_prisms(f), self.type_layers("floor", &f.type_name), self.floor_under(f).map(|u| u.1), k, false)
            }
            Element::Roof(r) => {
                self.slab_shape(self.roof_prisms(r), self.type_layers("roof", &r.type_name), self.roof_under(r).map(|u| u.1), k, false)
            }
            Element::Ceiling(c) => {
                // Measured as it is seen: a layer under its structure on its underside.
                let layers = self.type_layers("ceiling", &c.type_name);
                self.slab_shape(self.ceiling_prisms(c), layers, None, k, k.is_some_and(|k| interior(layers, k)))
            }
            Element::Component(c) => Shape::Mesh(self.component_pieces(c).into_iter().flat_map(|piece| piece.tris).collect()),
            other => return Err(format!("{} {id} has no parts", other.category())),
        })
    }

    /// Wall `id`'s `prisms` (`walls::prisms`, its doors and windows cut through), or with `layer`, what of each lies between
    /// that layer's two faces: across the wall from its exterior face in, as the 3D view cuts a wall into its layers, the
    /// outermost and the innermost taking whatever of the wall's ends lies past them.
    pub(super) fn wall_layer(&self, id: Id, prisms: &[walls::Prism], layer: Option<usize>) -> Vec<Prism> {
        let Some(w) = self.wall(id) else { return Vec::new() };
        let axis = Axis::of(w);
        let across = |q: P2| axis.project(q).1;
        let faces = walls::boundaries(self, w);
        let last = faces.len().saturating_sub(2);
        prisms
            .iter()
            .filter_map(|prism| {
                let mut ring = prism.ring.clone();
                if let Some(k) = layer {
                    if let Some(outer) = faces.get(k).filter(|_| k > 0) {
                        ring = geom::clip(&ring, |q| outer - across(q));
                    }
                    if let Some(inner) = faces.get(k + 1).filter(|_| k < last) {
                        ring = geom::clip(&ring, |q| across(q) - inner);
                    }
                    ring = super::solid::without_spikes(ring);
                }
                (ring.len() >= 3 && geom::area(&ring).abs() > 1e-6).then_some(Prism { ring, bottom: prism.bottom, top: prism.top })
            })
            .collect()
    }

    /// A ceiling's slab as prisms, as a floor's are (`floor_prisms`): its outline less its openings, from its underside
    /// up through its type's thickness.
    fn ceiling_prisms(&self, c: &Ceiling) -> Vec<(Vec<P2>, Plane, Plane)> {
        self.ceiling_slabs(c)
            .into_iter()
            .filter_map(|(face, rise)| {
                let under = face.first()?[2];
                Some((face.iter().map(|q| P2(q[0], q[1])).collect(), Plane::flat(under), Plane::flat(under + rise)))
            })
            .collect()
    }

    /// A floor's, a roof's or a ceiling's `pieces` (each a ring in plan from its underside's plane up to its top's), less
    /// the shafts through them, or with `layer`, that layer of each: its type's `layers` from the top down, each its
    /// share of the way down, or under a `variable` layer, those above it following the top, those below it the level
    /// underside and the variable one between (`Variable::bounds`). The main face is the top, every plane a piece's top
    /// lies in, or with `underside`, the bottom, looking down: a ceiling's finish under its structure, the face it shows.
    fn slab_shape(
        &self,
        pieces: Vec<(Vec<P2>, Plane, Plane)>,
        layers: &[Layer],
        variable: Option<Variable>,
        layer: Option<usize>,
        underside: bool,
    ) -> Shape {
        let mut prisms = Vec::new();
        for (ring, bottom, top) in pieces {
            // A shaft that reaches into the slab cuts all of it, so every layer of it: found on the whole slab.
            let rise = ring.iter().map(|q| top.at(*q) - bottom.at(*q)).fold(0.0, f64::max);
            let rings = self.less_shafts(&bottom.lift(&ring), rise).0;
            let (bottom, top) = match layer {
                None => (bottom, top),
                Some(k) => {
                    // How far down from the top each layer starts, where the top and the underside are `depth` apart.
                    let depth = top.z - bottom.z;
                    let starts = Variable::bounds(variable, layers, depth);
                    let at = |k: usize| {
                        let down = starts.get(k).copied().unwrap_or(depth);
                        match variable {
                            Some(v) if k > v.index => Plane { z: bottom.z + (depth - down), ..bottom },
                            _ => Plane { z: top.z - down, ..top },
                        }
                    };
                    (at(k + 1), at(k))
                }
            };
            prisms.extend(rings.into_iter().map(|ring| Prism { ring, bottom, top }));
        }
        let mut ways: Vec<P3> = Vec::new();
        let face = |p: &Prism| if underside { solid::normal(&p.bottom).map(|v| -v) } else { solid::normal(&p.top) };
        for way in prisms.iter().map(face) {
            if !ways.iter().any(|w| crate::view3d::dot(*w, way) >= 1.0 - 1e-12) {
                ways.push(way);
            }
        }
        Shape::Prisms(prisms, Facing::Along(ways))
    }
}

/// What a listing shows of part `id`, `p`, beside its own fields (`element_json`): the level it stands on, its host's
/// category and type, its layer's place in its host's type (from 1, as a type's layers are numbered) and what the layer
/// does, what it is made of, how thick it is, its net area and volume (or, where parts were divided from it, those
/// `divisions`, which hold them between them), what kind of part it is, the heritage set's values under the names they
/// are shown by ([`Heritage::NAMES`]), and its conflict, when it is in one. These are what a part's
/// values are read from by name (`schedule::fields` of `part`): by a view filter's rules, a schedule's fields, Filter on
/// a selection and a tag.
pub(crate) fn json(m: &Model, id: Id, p: &BuildingPart, extra: &mut Map<String, Value>) {
    let Some(state) = m.part_state(id) else { return };
    extra.insert("level".into(), json!(m.elements.get(id).and_then(|e| m.level_of(e))));
    let host = m.elements.get(p.host);
    extra.insert("host_category".into(), json!(host.map(Element::category)));
    let host_type = match host {
        Some(Element::Wall(w)) => Some(&w.type_name),
        Some(Element::Floor(f)) => Some(&f.type_name),
        Some(Element::Roof(r)) => Some(&r.type_name),
        Some(Element::Ceiling(c)) => Some(&c.type_name),
        Some(Element::Component(c)) => Some(&c.type_name),
        _ => None,
    };
    if let Some(name) = host_type {
        extra.insert("host_type".into(), json!(name));
    }
    // What kind of part it is, said even where it is none of IFC's: its own field is left out then.
    extra.insert("predefined_type".into(), json!(p.predefined_type.name()));
    if let Some((k, function)) = state.layer {
        extra.insert("layer".into(), json!(k + 1));
        extra.insert("function".into(), json!(function));
    }
    // Its own material is the field it holds; what it is made of, whichever says so, is shown under the same name.
    if !state.material.is_empty() {
        extra.insert("material".into(), json!(state.material));
    }
    extra.insert("own_material".into(), json!(p.material.is_some()));
    if let Some(t) = state.thickness {
        extra.insert("thickness".into(), json!(t));
    }
    // What was divided from it holds what it measures: it is their sum, and is counted in them.
    let divisions = m.part_divisions(id);
    if divisions.is_empty() {
        // To the square centimetre and the cubic centimetre: a patch of plaster is small.
        if let Some(area) = state.net_area {
            extra.insert("area_m2".into(), json!((area / 1e2).round() / 1e4));
        }
        extra.insert("volume_m3".into(), json!((state.net_volume / 1e3).round() / 1e6));
    } else {
        extra.insert("divisions".into(), json!(divisions));
    }
    // Which piece of its parent's division it is, as its key reads; and how it is divided, in the model, with what of it
    // no longer meets it.
    if let Some(key) = &p.piece {
        extra.insert("piece".into(), json!(key.to_string()));
    }
    if let (Some(recipe), Some(frame)) = (&p.division, m.element_frame(p.host)) {
        extra.insert("division".into(), json!(frame.model_recipe(recipe)));
        let made = m.part_solid(p).and_then(|solid| m.part_division(p, &solid));
        let conflicts: Vec<String> = match made {
            Ok(outcome) => outcome.conflicts.iter().map(|(at, c)| format!("{at}: {c}")).collect(),
            Err(e) => vec![e],
        };
        if !conflicts.is_empty() {
            extra.insert("division_conflicts".into(), json!(conflicts));
        }
    }
    let h = &p.heritage;
    let [su, period, decay, severity, intervention] = Heritage::NAMES;
    for (name, text) in [(su, &h.su_code), (period, &h.historical_period), (intervention, &h.intervention_type)] {
        if !text.is_empty() {
            extra.insert(name.into(), json!(text));
        }
    }
    if let Some(d) = &h.decay_pathology {
        extra.insert(decay.into(), json!(d.label()));
    }
    if let Some(s) = h.decay_severity {
        extra.insert(severity.into(), json!(s));
    }
    // What its material says of its weight and its heat, and what that makes of the part: how much it weighs, and, one
    // layer of one material, how much it resists heat across its thickness (m²·K/W).
    if let Some(x) = m.materials.get(&state.material) {
        let millionth = |v: f64| (v * 1e6).round() / 1e6;
        for ((key, ..), v) in crate::model::Material::PHYSICS.iter().zip(x.physics()) {
            if let Some(v) = v {
                extra.insert((*key).into(), json!(v));
            }
        }
        if let Some(density) = x.known_density().filter(|_| divisions.is_empty() && state.conflict.is_none()) {
            extra.insert("mass_kg".into(), json!(millionth(density * state.net_volume / 1e9)));
        }
        if let (Some(conductivity), Some(t), Some(_)) = (x.conductivity, state.thickness, state.layer) {
            extra.insert("thermal_resistance".into(), json!(millionth(t / 1e3 / conductivity)));
        }
    }
    if let Some(conflict) = state.conflict {
        extra.insert("conflict".into(), json!(conflict));
    }
}

/// Whether layer `k` of a wall's `layers` (from its exterior in), or a ceiling's (from its top down), lies on the interior
/// side of its structure, so that its area is its interior face's, a ceiling's underside: past the last structure layer,
/// or, with none, past the thickest (the first of the thickest).
fn interior(layers: &[crate::model::Layer], k: usize) -> bool {
    let core = layers
        .iter()
        .rposition(|l| l.function == crate::model::Function::Structure)
        .or_else(|| layers.iter().enumerate().max_by(|a, b| a.1.thickness.total_cmp(&b.1.thickness).then(b.0.cmp(&a.0))).map(|(i, _)| i));
    core.is_some_and(|c| k > c)
}
