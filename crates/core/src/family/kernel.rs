//! Family forms and the voids that cut them. A backend receives the original form recipe, including
//! analytic sketch curves, and borrows the family's formula cache. Only the finished solids need to
//! become mesh pieces for existing consumers. Adaptive and project-view booleans have separate builders.

use super::{
    Family, Form, Node, Piece, Val,
    faces::{self, FormFace, Table},
    heights,
};
use crate::csg;
use crate::view3d::P3;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Mesh {
    pub tris: Vec<[P3; 3]>,
    pub caps: usize,
    pub faces: Vec<u32>,
    pub keys: Vec<FormFace>,
}

pub(super) trait FormKernel {
    type Solid: Clone + Into<Piece>;
    type Cutter;

    /// Build the visible form in family coordinates. Hidden forms return `None`.
    fn form<'a>(
        &self,
        family: &'a Family,
        form: &'a Form,
        values: &BTreeMap<String, Val>,
        read: &mut HashMap<&'a str, Result<Node, String>>,
    ) -> Result<Option<Self::Solid>, String>;

    /// Keep just the geometry that subtraction needs.
    fn cutter(&self, solid: Self::Solid, guid: crate::ids::Guid) -> Self::Cutter;

    /// Whether this backend accepts extrusions with holes for through-cuts.
    fn profile_holes(&self) -> bool;
    fn may_cut(&self, solid: &Self::Solid, cutter: &Self::Cutter) -> bool;
    fn sweep_holes(&self, solid: &mut Self::Solid, profile: &super::through::Extrusion) -> bool;

    /// Subtract the cutter using the shared budget. During validation, report whether it removed material.
    fn cut(&self, solid: &mut Self::Solid, cutter: &Self::Cutter, budget: &mut csg::Meter, record: bool) -> Result<bool, String>;
}

pub(super) struct MeshKernel {
    profile_holes: bool,
}

impl MeshKernel {
    pub const PROFILE: Self = Self { profile_holes: true };
    #[cfg(test)]
    pub const BASELINE: Self = Self { profile_holes: false };
}

impl FormKernel for MeshKernel {
    type Solid = Piece;
    type Cutter = Mesh;

    fn form<'a>(
        &self,
        family: &'a Family,
        form: &'a Form,
        values: &BTreeMap<String, Val>,
        read: &mut HashMap<&'a str, Result<Node, String>>,
    ) -> Result<Option<Piece>, String> {
        family.mesh_form(form, values, read)
    }

    fn cutter(&self, solid: Piece, guid: crate::ids::Guid) -> Self::Cutter {
        Mesh { tris: solid.tris, caps: solid.caps, faces: solid.faces, keys: solid.keys.iter().map(|key| faces::cut(guid, key)).collect() }
    }

    fn may_cut(&self, solid: &Piece, cutter: &Self::Cutter) -> bool {
        !csg::misses(&solid.tris, &cutter.tris)
    }

    fn profile_holes(&self) -> bool {
        self.profile_holes
    }

    fn sweep_holes(&self, solid: &mut Piece, profile: &super::through::Extrusion) -> bool {
        let edges: Vec<_> = profile.edges.iter().flatten().cloned().collect();
        let Ok(Mesh { tris, caps, mut faces, mut keys }) = super::sweep(&profile.regions, &edges, profile.from, profile.to, &profile.frame)
        else {
            return false;
        };
        let expected = profile
            .regions
            .iter()
            .map(|r| {
                let vertices = r.outer.len() + r.holes.iter().map(Vec::len).sum::<usize>();
                2 * (vertices + 2 * r.holes.len() - 2)
            })
            .sum::<usize>();
        // Constrained triangulation can merge near-coincident corners. Keep the original cut if the caps lost a vertex.
        if caps != expected {
            return false;
        }
        (solid.bottom, solid.top) = heights(&tris);
        solid.caps = tris.len();
        solid.round = false;
        solid.tris = tris;
        faces::prune(&mut faces, &mut keys);
        solid.faces = faces;
        solid.keys = keys;
        true
    }

    fn cut(&self, solid: &mut Piece, cutter: &Self::Cutter, budget: &mut csg::Meter, record: bool) -> Result<bool, String> {
        let mut table = Table::of(solid.keys.clone());
        let ids: Vec<_> = cutter.keys.iter().map(|key| table.id(key.clone())).collect();
        let tool_faces: Vec<_> = cutter.faces.iter().map(|i| ids.get(*i as usize).copied().unwrap_or_else(|| table.all())).collect();
        let (tris, mut faces) = csg::subtract_tagged(&solid.tris, &solid.faces, &cutter.tris, &tool_faces, budget)?;
        let mut removed = false;
        if tris != solid.tris {
            removed = record && super::removes_material(&solid.tris, &tris);
            // The outline seen from above is retained after a cut.
            (solid.bottom, solid.top) = heights(&tris);
            solid.caps = tris.len();
            solid.round = false;
            solid.tris = tris;
            faces::prune(&mut faces, &mut table.keys);
            solid.faces = faces;
            solid.keys = table.keys;
        }
        Ok(removed)
    }
}
