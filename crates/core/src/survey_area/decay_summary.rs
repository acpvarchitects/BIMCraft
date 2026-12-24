//! The classified observations on exposed Parts, shared by the schedule and view legends.
//! One survey counts once, even when a joint splits its footprint between several pieces.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::model::{Element, Guid, Id, Model};
use crate::shared::Identity;

pub(crate) const NAME: &str = bimcraft_i18n::msg!("Decay Summary");
pub(crate) const CATEGORY: &str = "surveydecay";

/// Keep a numbered starter when another view already has the default name.
pub(crate) fn schedule_name(m: &Model) -> String {
    let defaults = crate::language::Language::ALL.map(|language| language.word(NAME));
    let existing = m
        .lookup()
        .rare("schedule")
        .filter_map(|id| {
            let Element::Schedule(sc) = m.elements.get(id)? else { return None };
            if sc.category() != CATEGORY {
                return None;
            }
            let number = defaults
                .iter()
                .filter_map(|&base| {
                    if sc.name == base {
                        return Some(1);
                    }
                    sc.name.strip_prefix(base)?.strip_prefix(' ')?.parse::<u64>().ok().filter(|n| *n >= 2)
                })
                .min()?;
            Some((number, &sc.name))
        })
        .min();
    existing.map_or_else(|| m.free_view_name(m.language.word(NAME), false), |(_, name)| name.clone())
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Observation {
    pub condition: String,
    pub severity: Option<u8>,
    pub area_mm2: f64,
    pub volume_mm3: Option<f64>,
}

impl Observation {
    /// The last component always holds the grade, even for a custom condition containing a separator.
    pub(crate) fn value(&self) -> String {
        let grade = self.severity.map_or_else(|| "—".into(), |n| n.to_string());
        format!("{} · {grade}", self.condition)
    }
}

/// Keep small surveys to the mm³ and below. Round only after summing, in metric units.
pub(crate) fn metric(x: f64) -> f64 {
    (x * 1e12).round() / 1e12
}

#[derive(Default)]
pub(crate) struct Observations {
    pub rows: BTreeMap<Id, Observation>,
    pub notes: Vec<String>,
}

impl Observations {
    fn measure(m: &Model) -> Self {
        let mut out = Self::default();
        let mut skipped = 0;
        // The surveys of one host are measured one after another, since they share its face and its Parts' solids.
        let mut hosts = BTreeMap::<Guid, Vec<Id>>::new();
        for (&id, element) in &m.elements {
            if let Element::SurveyArea(area) = element
                && area.condition.is_some()
                && area.kind.is_area()
            {
                hosts.entry(area.host).or_default().push(id);
            }
        }
        let mut measured = BTreeMap::new();
        for (guid, surveys) in hosts {
            if m.parts_of(guid).is_empty() {
                continue;
            }
            let mut host = super::parts::Host::new(m);
            for id in surveys {
                if let Some(Element::SurveyArea(area)) = m.elements.get(id) {
                    measured.insert(id, (area, host.measure(area)));
                }
            }
        }
        for (id, (area, made)) in measured {
            let Some(condition) = &area.condition else { continue };
            let breakdown = match made {
                Ok(b) => b,
                Err(reason) => {
                    skipped += 1;
                    if out.notes.len() < 5 {
                        out.notes.push(format!("Survey area {id} was skipped. {reason}"));
                    }
                    continue;
                }
            };
            if breakdown.shares.is_empty() {
                continue;
            }
            let area_mm2 = breakdown.shares.iter().map(|share| share.area_mm2).sum();
            let volume_mm3 = breakdown.shares.iter().map(|share| share.volume_mm3).sum();
            out.rows.insert(id, Observation { condition: condition.label().into(), severity: area.severity, area_mm2, volume_mm3 });
        }
        if skipped > out.notes.len() {
            out.notes.push(format!("{} more survey areas could not be measured.", skipped - out.notes.len()));
        }
        out
    }
}

// Clipping a survey against all its leaf meshes can be expensive. A redraw, a new frame of the
// schedule or another view of the same model can share the result. Never hold a lock while measuring.
#[derive(Default)]
pub(crate) struct Cache(Mutex<Option<Entry>>);

struct Entry {
    elements: (u64, u64),
    types: Identity<crate::model::Types>,
    families: Identity<BTreeMap<String, crate::family::Family>>,
    materials: Identity<BTreeMap<String, crate::model::Material>>,
    measured: Arc<Observations>,
}

impl Cache {
    pub(crate) fn clear(&self) {
        if let Ok(mut entry) = self.0.lock() {
            *entry = None;
        }
    }

    pub(crate) fn get(&self, m: &Model) -> Arc<Observations> {
        let elements = m.elements.state();
        if let Ok(kept) = self.0.lock()
            && let Some(entry) = kept.as_ref()
            && entry.elements == elements
            && entry.types.is_of(&m.types)
            && entry.families.is_of(&m.families)
            && entry.materials.is_of(&m.materials)
        {
            return Arc::clone(&entry.measured);
        }
        let measured = Arc::new(Observations::measure(m));
        if let Ok(mut kept) = self.0.lock() {
            *kept = Some(Entry {
                elements,
                types: m.types.identity(),
                families: m.families.identity(),
                materials: m.materials.identity(),
                measured: Arc::clone(&measured),
            });
        }
        measured
    }
}
