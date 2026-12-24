//! The solids of the parts of a wall that is no upright prisms: a shaped one, or one that ends on a shaped face, bent as its
//! faces are; and one that a family's own voids cut (a window's, or those of a component on its face). The whole wall's solid
//! is taken apart into its layers once and kept until the model changes, since every part, view and schedule of the wall
//! asks for them.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use super::solid::{self, Prism};
use crate::family::Family;
use crate::model::{Id, Model, Types};
use crate::shared::Identity;
use crate::view3d::P3;
use crate::walls::{self, shape::Shaper};

/// The most triangles kept: past it, those kept go.
const MAX_KEPT: usize = 2_000_000;

/// The wall's solid, and each of its layers' from the exterior in, or why it can't be taken apart into them.
pub(crate) struct Bent {
    pub whole: Vec<[P3; 3]>,
    pub layers: Result<Vec<Vec<[P3; 3]>>, String>,
}

impl Bent {
    /// Wall `id` taken apart, less the voids that cut it. Should cutting fail (too many faces, a void that isn't closed),
    /// every opening cuts its rectangle, as in the wall's own solid.
    fn of(m: &Model, id: Id, shaper: Option<&Shaper>) -> Bent {
        let made = Bent::made(m, id, shaper, walls::prisms(m, id, true));
        let voids = walls::host_voids_in(m, id, None);
        if voids.is_empty() {
            return made;
        }
        made.less(&voids).unwrap_or_else(|| Bent::made(m, id, shaper, walls::prisms_rect_in(m, id, None)))
    }

    /// Each solid less `voids`; none where one can't be cut.
    fn less(&self, voids: &[Vec<[P3; 3]>]) -> Option<Bent> {
        let whole = less(&self.whole, voids)?;
        let layers = match &self.layers {
            Ok(layers) => Ok(layers.iter().map(|layer| less(layer, voids)).collect::<Option<_>>()?),
            Err(e) => Err(e.clone()),
        };
        Some(Bent { whole, layers })
    }

    fn made(m: &Model, id: Id, shaper: Option<&Shaper>, prisms: Vec<walls::Prism>) -> Bent {
        let Some(shaper) = shaper else {
            let count = m.wall(id).map_or(0, |w| walls::boundaries(m, w).len().saturating_sub(1));
            let layers = (0..count).map(|k| solid::mesh(&m.wall_layer(id, &prisms, Some(k)))).collect();
            return Bent { whole: solid::mesh(&m.wall_layer(id, &prisms, None)), layers: Ok(layers) };
        };
        let mut twins = Vec::new();
        let prisms: Vec<Prism> =
            prisms.into_iter().map(|p| Prism { ring: shaper.twinned(&p.ring, &mut twins), bottom: p.bottom, top: p.top }).collect();
        let whole = shaper.bend(&solid::mesh(&prisms), &twins);
        let layers = shaper.layers(&whole);
        Bent { whole, layers }
    }

    fn size(&self) -> usize {
        self.whole.len() + self.layers.iter().flatten().map(Vec::len).sum::<usize>()
    }
}

/// `solid` less what `voids` take of it, closed again: a cut leaves edges that meet others along them. None where it can't be
/// cut.
fn less(solid: &[[P3; 3]], voids: &[Vec<[P3; 3]>]) -> Option<Vec<[P3; 3]>> {
    let mut meter = crate::csg::Meter::default();
    let mut left = solid.to_vec();
    for void in voids {
        if left.is_empty() {
            return Some(left);
        }
        left = crate::csg::subtract(&left, void, &mut meter).ok()?;
    }
    if left.is_empty() || left == solid {
        return Some(left);
    }
    crate::divide::tidied(&left).ok().filter(|t| solid::closed(t))
}

/// The walls taken apart, with the elements, types and families they were made from.
#[derive(Default)]
pub(crate) struct Cache(Mutex<Option<Kept>>);

struct Kept {
    elements: (u64, u64),
    types: Identity<Types>,
    families: Identity<BTreeMap<String, Family>>,
    walls: HashMap<Id, Arc<Bent>>,
}

impl Cache {
    pub(crate) fn clear(&self) {
        if let Ok(mut kept) = self.0.lock() {
            *kept = None;
        }
    }

    /// Wall `id`, bent by its `shaper` if any, taken apart. The shaper of a surveyed face takes long to make, so it is asked for
    /// only where the wall isn't kept. Never made with the lock held.
    pub(crate) fn get(&self, m: &Model, id: Id, shaper: impl FnOnce() -> Option<Shaper>) -> Arc<Bent> {
        let elements = m.elements.state();
        let holds = |k: &Kept| k.elements == elements && k.types.is_of(&m.types) && k.families.is_of(&m.families);
        if let Ok(kept) = self.0.lock()
            && let Some(bent) = kept.as_ref().filter(|k| holds(k)).and_then(|k| k.walls.get(&id))
        {
            return Arc::clone(bent);
        }
        let bent = Arc::new(Bent::of(m, id, shaper().as_ref()));
        if let Ok(mut kept) = self.0.lock() {
            let size = |k: &Kept| k.walls.values().map(|b| b.size()).sum::<usize>();
            if !kept.as_ref().is_some_and(|k| holds(k) && size(k) + bent.size() <= MAX_KEPT) {
                *kept = Some(Kept { elements, types: m.types.identity(), families: m.families.identity(), walls: HashMap::new() });
            }
            if let Some(k) = kept.as_mut() {
                k.walls.insert(id, Arc::clone(&bent));
            }
        }
        bent
    }
}
