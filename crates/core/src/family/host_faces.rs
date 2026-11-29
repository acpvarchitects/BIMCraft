//! Implicit dimension references to the two faces of a door's or window's wall.

use super::{DimRef, Family, Frame};
use crate::ids::Guid;
use std::collections::BTreeSet;

pub const HOST_EXTERIOR: Guid = Guid::from_u128(0x9e3c_0a10_1f0b_4d8c_8a5e_0000_0000_00a4);
pub const HOST_INTERIOR: Guid = Guid::from_u128(0x9e3c_0a10_1f0b_4d8c_8a5e_0000_0000_00a5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostFace {
    Exterior,
    Interior,
}

impl HostFace {
    pub const BOTH: [Self; 2] = [Self::Exterior, Self::Interior];

    pub fn guid(self) -> Guid {
        match self {
            Self::Exterior => HOST_EXTERIOR,
            Self::Interior => HOST_INTERIOR,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Exterior => "Exterior",
            Self::Interior => "Interior",
        }
    }

    /// The family sits by its origin at mid-wall. Both frames point out of the wall and their local y points up.
    pub fn frame(self, origin_y: f64, thickness: f64) -> Frame {
        let side = match self {
            Self::Exterior => 1.0,
            Self::Interior => -1.0,
        };
        Frame { origin: [0.0, origin_y + side * thickness / 2.0, 0.0], x: [-side, 0.0, 0.0], y: [0.0, 0.0, 1.0], z: [0.0, side, 0.0] }
    }
}

impl Family {
    /// A plane explicitly given the same GUID in an older family keeps its identity and behavior.
    pub fn host_face(&self, guid: Guid) -> Option<HostFace> {
        let face = match guid {
            HOST_EXTERIOR => HostFace::Exterior,
            HOST_INTERIOR => HostFace::Interior,
            _ => return None,
        };
        (self.category.hosted() && !self.planes.iter().any(|p| p.guid == guid)).then_some(face)
    }

    /// A saved dimension on a historical explicit plane loses its witness when that plane is
    /// removed. Its GUID becoming available as an implicit wall face must not retarget the lock.
    pub(crate) fn invalid_dimensions_after_edit(&self, previous: Option<&Self>) -> Vec<usize> {
        let mut invalid = self.dangling_dimensions();
        let Some(previous) = previous else { return invalid };
        for face in HostFace::BOTH {
            let guid = face.guid();
            if !previous.planes.iter().any(|p| p.guid == guid) || self.host_face(guid).is_none() {
                continue;
            }
            let witness = DimRef::Plane(guid);
            let measured = previous.dimensions.iter().filter(|d| d.refs.contains(&witness));
            let guids: BTreeSet<_> = measured.clone().map(|d| d.guid).collect();
            let ids: BTreeSet<_> = measured.map(|d| d.id).collect();
            for (i, dim) in self.dimensions.iter().enumerate() {
                if !dim.refs.contains(&witness) {
                    continue;
                }
                let carried = if !dim.guid.is_nil() {
                    guids.contains(&dim.guid)
                } else if !crate::ids::unset(&dim.id) {
                    ids.contains(&dim.id)
                } else {
                    // A definition loaded without part IDs matches the old parts by position.
                    previous.dimensions.get(i).is_some_and(|d| d.refs.contains(&witness))
                };
                if carried {
                    invalid.push(i);
                }
            }
        }
        invalid.sort_unstable();
        invalid.dedup();
        invalid
    }
}
