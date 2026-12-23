//! The solids of a shaped wall's parts, or of those of a wall that ends on a shaped face: the whole wall's solid, bent as its
//! faces are, taken apart into its layers once and kept until the model changes, since every part, view and schedule of the
//! wall asks for them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::solid::{self, Prism};
use crate::model::{Id, Model, Types};
use crate::shared::Identity;
use crate::view3d::P3;
use crate::walls::{self, shape::Shaper};

/// The most triangles kept: past it, those kept go.
const MAX_KEPT: usize = 2_000_000;

/// A bent wall's solid, and each of its layers' from the exterior in, or why it can't be taken apart into them.
pub(crate) struct Bent {
    pub whole: Vec<[P3; 3]>,
    pub layers: Result<Vec<Vec<[P3; 3]>>, String>,
}

impl Bent {
    fn of(m: &Model, id: Id, shaper: &Shaper) -> Bent {
        let mut twins = Vec::new();
        let prisms: Vec<Prism> = walls::prisms(m, id, true)
            .into_iter()
            .map(|p| Prism { ring: shaper.twinned(&p.ring, &mut twins), bottom: p.bottom, top: p.top })
            .collect();
        let whole = shaper.bend(&solid::mesh(&prisms), &twins);
        let layers = shaper.layers(&whole);
        Bent { whole, layers }
    }

    fn size(&self) -> usize {
        self.whole.len() + self.layers.iter().flatten().map(Vec::len).sum::<usize>()
    }
}

/// The bent walls taken apart, with the elements and types they were made from.
#[derive(Default)]
pub(crate) struct Cache(Mutex<Option<Kept>>);

struct Kept {
    elements: (u64, u64),
    types: Identity<Types>,
    walls: HashMap<Id, Arc<Bent>>,
}

impl Cache {
    pub(crate) fn clear(&self) {
        if let Ok(mut kept) = self.0.lock() {
            *kept = None;
        }
    }

    /// Wall `id`, which `shaper` bends, taken apart. Never made with the lock held.
    pub(crate) fn get(&self, m: &Model, id: Id, shaper: &Shaper) -> Arc<Bent> {
        let elements = m.elements.state();
        let holds = |k: &Kept| k.elements == elements && k.types.is_of(&m.types);
        if let Ok(kept) = self.0.lock()
            && let Some(bent) = kept.as_ref().filter(|k| holds(k)).and_then(|k| k.walls.get(&id))
        {
            return Arc::clone(bent);
        }
        let bent = Arc::new(Bent::of(m, id, shaper));
        if let Ok(mut kept) = self.0.lock() {
            let size = |k: &Kept| k.walls.values().map(|b| b.size()).sum::<usize>();
            if !kept.as_ref().is_some_and(|k| holds(k) && size(k) + bent.size() <= MAX_KEPT) {
                *kept = Some(Kept { elements, types: m.types.identity(), walls: HashMap::new() });
            }
            if let Some(k) = kept.as_mut() {
                k.walls.insert(id, Arc::clone(&bent));
            }
        }
        bent
    }
}
