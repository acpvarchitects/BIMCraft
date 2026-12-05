//! Colour fill: what a view shows of one category, each element filled in the colour of the value it holds of one of its
//! fields, with a legend of the values and their colours. A decay map of a facade's survey areas by their condition is one;
//! so is a plan of rooms by department, or of walls by fire rating. One scheme for every category: a view holds a
//! [`ColourFill`] for each category it colours ([`super::Graphics::colour_fills`]), and its [`super::Look`] gives each
//! element its colour as the fill of its surfaces and its cut, under the view's filters and the element's own override.
//!
//! The colours are the same in every view and in every run, so two drawings of one survey read alike. A value that is a
//! decay term has its own colour ([`Decay::colour`]); a severity, 1 (slight) to 5 (the worst), runs from pale yellow to dark
//! red; any other value takes the colour its own text comes to (a hash of it, into a palette of 72), so it keeps it as the
//! survey grows, and where two of the project's values come to one colour the later in order takes the next free. A view
//! may choose others, by value. An element that holds no value is [`NOT_SET`], or what the view chooses for `""`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::decay::Decay;
use crate::geom::P2;
use crate::model::{Element, Id, MAX_COORD, MAX_TEXT, Model};
use crate::rooms::Rooms;

/// The colour of what holds no value of what its view's colour fill goes by: a neutral grey, unless the view chooses.
pub const NOT_SET: [u8; 3] = [200, 200, 200];

/// The most values a colour fill chooses colours for.
pub const MAX_COLOURS: usize = 256;

/// How a severity is coloured, 1 (slight) to 5 (the worst): pale yellow through orange to dark red.
const RAMP: [[u8; 3]; 5] = [[255, 235, 150], [255, 190, 90], [250, 140, 50], [225, 70, 30], [165, 15, 25]];

/// How many colours the palette has: 24 hues, 15 degrees apart, in three bands of lightness.
const SLOTS: usize = 72;

/// A view's colour fill of one category: the field its elements are coloured by (`by`, as their schedule names it:
/// `Condition`, `Severity`, `Survey`, a project parameter), the colours it chooses by value (`""`: what holds none), and
/// where it draws its legend, if anywhere: the legend's top left corner in the view's own millimetres (a plan's x and y; a
/// section's or an elevation's along its line from its start, and up), and in a 3D view mm of paper from the picture's
/// top left corner.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColourFill {
    pub by: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<String, [u8; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend: Option<P2>,
}

/// The categories a view colours by value: those of the model a schedule lists, by their fields.
pub fn categories() -> Vec<&'static str> {
    crate::schedule::categories().into_iter().filter(|c| super::MODEL.contains(c)).collect()
}

/// Whether a view colours category `c` by value ([`categories`]).
pub fn category(c: &str) -> bool {
    super::MODEL.contains(&c) && crate::schedule::categories().contains(&c)
}

/// A row of a colour fill's legend: a value (none: what holds none), its colour, how many of the view's elements hold it,
/// and their area, mm², where the category has one to add up (a survey area's net area).
#[derive(Clone, Debug, PartialEq)]
pub struct LegendRow {
    pub value: Option<String>,
    pub color: [u8; 3],
    pub count: usize,
    pub area: f64,
}

/// Colour `slot` of the palette, of [`SLOTS`]: a hue seven steps of 15 degrees on from the last, so neighbours are far
/// apart, at full strength for the first 24, then lighter, then darker.
fn palette(slot: usize) -> [u8; 3] {
    let hue = (slot * 7 % 24) as f64 * 15.0;
    let (s, l) = [(0.75, 0.50), (0.60, 0.72), (0.70, 0.32)][slot / 24 % 3];
    // HSL to RGB.
    let c = (1.0 - (2.0 * l - 1.0f64).abs()) * s;
    let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let (r, g, b) = match (hue / 60.0) as usize {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r, g, b].map(|v| ((v + l - c / 2.0) * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// A number of a text that is the same on every machine and in every run (FNV-1a): where in the palette a value starts.
fn hashed(text: &str) -> usize {
    let h = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    (h % SLOTS as u64) as usize
}

/// The decay term `v` is the label of, exactly.
fn decay_of(v: &str) -> Option<&'static Decay> {
    Decay::NAMED.iter().find(|d| d.label() == v)
}

/// Whether field `by` is a severity, whose values 1 to 5 take the ramp.
fn is_severity(by: &str) -> bool {
    by.to_ascii_lowercase().contains("severity")
}

impl ColourFill {
    /// What's wrong with it, if anything, as category `category`'s of view `who`: a field's name, no more colours than one
    /// holds, a legend's corner within the model's reach. That the field is one the category has is the command's to check:
    /// a field no element holds colours every one as not set.
    pub fn check(&self, who: &str, category: &str) -> Result<(), String> {
        if self.by.trim().is_empty() || self.by.chars().count() > MAX_TEXT {
            return Err(format!("{who}: its colour fill of {category} goes by a field's name, 1 to {MAX_TEXT} characters"));
        }
        if self.colors.len() > MAX_COLOURS || self.colors.keys().any(|k| k.chars().count() > MAX_TEXT) {
            return Err(format!(
                "{who}: its colour fill of {category} chooses up to {MAX_COLOURS} colours, each for a value of up to {MAX_TEXT} characters"
            ));
        }
        if let Some(p) = self.legend
            && !(p.is_finite() && p.0.abs() <= MAX_COORD && p.1.abs() <= MAX_COORD)
        {
            return Err(format!("{who}: its colour fill's legend stands at a point within {MAX_COORD} mm"));
        }
        Ok(())
    }

    /// What element `e` (`id`) holds of the field the fill goes by, as its schedule shows it; none where it holds none. A
    /// survey area's own fields and any element's project parameters are read as they are; any other field as its
    /// schedule works it out, with `rooms` made the first time one is needed.
    pub fn value<'m>(&self, m: &'m Model, id: Id, e: &Element, rooms: &mut Option<Rooms<'m>>) -> Option<String> {
        let text = |s: &str| Some(s.trim()).filter(|s| !s.is_empty()).map(String::from);
        if let Element::SurveyArea(a) = e {
            match self.by.as_str() {
                "Condition" => return a.condition.as_ref().and_then(|d| text(d.label())),
                "Severity" => return a.severity.map(|n| n.to_string()),
                "Kind" => return text(a.kind.label()),
                "Survey" => return a.survey.as_deref().and_then(text),
                "Description" => return text(&a.description),
                "Intervention" => return text(&a.intervention),
                _ => {}
            }
        }
        if let Some(v) = e.params().and_then(|p| p.get(&self.by)) {
            return match v {
                serde_json::Value::String(s) => text(s),
                serde_json::Value::Null => None,
                serde_json::Value::Bool(b) => Some(if *b { "Yes" } else { "No" }.to_string()),
                other => Some(other.to_string()),
            };
        }
        let rooms = rooms.get_or_insert_with(|| Rooms::new(m));
        crate::schedule::field_text_with(m, id, &self.by, rooms).and_then(|t| text(&t))
    }

    /// The colour of each of `values` (the project's), as the module's notes say: the view's own where it chose one.
    pub fn colours(&self, values: &BTreeSet<String>) -> BTreeMap<String, [u8; 3]> {
        let mut out = BTreeMap::new();
        let mut taken = [false; SLOTS];
        let severity = is_severity(&self.by);
        for v in values {
            if let Some(c) = decay_of(v).and_then(Decay::colour) {
                out.insert(v.clone(), c);
                continue;
            }
            if severity && let Some(c) = v.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|k| RAMP.get(k)) {
                out.insert(v.clone(), *c);
                continue;
            }
            // Its own text's colour, or the next one free; with none free, its own text's after all.
            let first = hashed(v);
            let slot = (0..SLOTS).map(|k| (first + k) % SLOTS).find(|k| taken.get(*k) == Some(&false)).unwrap_or(first);
            if let Some(t) = taken.get_mut(slot) {
                *t = true;
            }
            out.insert(v.clone(), palette(slot));
        }
        for (v, c) in &self.colors {
            if !v.is_empty() {
                out.insert(v.clone(), *c);
            }
        }
        out
    }

    /// The colour of what holds `value`, among `colours` ([`ColourFill::colours`]).
    pub fn colour(&self, colours: &BTreeMap<String, [u8; 3]>, value: Option<&str>) -> [u8; 3] {
        match value {
            Some(v) => colours.get(v).copied().unwrap_or(NOT_SET),
            None => self.colors.get("").copied().unwrap_or(NOT_SET),
        }
    }

    /// Where a value comes among the others in a legend: a decay term by its place in the list, a number by what it is,
    /// then the rest in natural order; what holds none, last.
    fn place(value: &Option<String>) -> (usize, f64, String) {
        let Some(v) = value else { return (3, 0.0, String::new()) };
        if let Some(k) = Decay::NAMED.iter().position(|d| d.label() == v) {
            return (0, k as f64, String::new());
        }
        match v.parse::<f64>() {
            Ok(n) if n.is_finite() => (1, n, String::new()),
            _ => (2, 0.0, v.clone()),
        }
    }
}

/// The colour of each element of category `category` in project `m` that colour fill `fill` gives a colour to, and the
/// value each holds: every one in the project, so that a value's colour is the same in every view.
pub fn coloured(m: &Model, category: &str, fill: &ColourFill) -> BTreeMap<Id, (Option<String>, [u8; 3])> {
    let mut rooms = None;
    let held: Vec<(Id, Option<String>)> = m
        .elements
        .iter()
        .filter(|(_, e)| super::category_of(m, e) == category)
        .map(|(id, e)| (*id, fill.value(m, *id, e, &mut rooms)))
        .collect();
    let values: BTreeSet<String> = held.iter().filter_map(|(_, v)| v.clone()).collect();
    let colours = fill.colours(&values);
    held.into_iter()
        .map(|(id, v)| {
            let c = fill.colour(&colours, v.as_deref());
            (id, (v, c))
        })
        .collect()
}

/// The legend of colour fill `fill` of `category` over the elements `ids` a view draws: a row for each value among them,
/// in the order [`ColourFill::place`] gives, with its colour, how many hold it and their area.
pub fn legend(m: &Model, category: &str, fill: &ColourFill, ids: &BTreeSet<Id>) -> Vec<LegendRow> {
    let all = coloured(m, category, fill);
    let mut rows: BTreeMap<Option<String>, LegendRow> = BTreeMap::new();
    for id in ids {
        let Some((value, color)) = all.get(id) else { continue };
        let area = match m.elements.get(*id) {
            Some(Element::SurveyArea(a)) => m.survey_resolved(a).net,
            _ => 0.0,
        };
        let row = rows.entry(value.clone()).or_insert_with(|| LegendRow { value: value.clone(), color: *color, count: 0, area: 0.0 });
        row.count += 1;
        row.area += area;
    }
    let mut out: Vec<LegendRow> = rows.into_values().collect();
    out.sort_by(|a, b| {
        let (p, q) = (ColourFill::place(&a.value), ColourFill::place(&b.value));
        p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)).then_with(|| crate::schedule::natural_text(&p.2, &q.2))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_fill_colours_are_the_same_every_run_and_apart() {
        let fill = ColourFill { by: "Condition".into(), ..ColourFill::default() };
        let values: BTreeSet<String> = ["Crust", "Graffiti", "Our own", "Another of ours"].map(String::from).into();
        let c = fill.colours(&values);
        assert_eq!(c["Crust"], Decay::Crust.colour().unwrap(), "a decay term has its own colour");
        assert_ne!(c["Our own"], c["Another of ours"], "two of the project's own values come to two colours");
        assert_eq!(c, fill.colours(&values), "the same every run");
        assert_eq!(fill.colour(&c, None), NOT_SET);
        let severity = ColourFill { by: "Severity".into(), ..ColourFill::default() };
        let s = severity.colours(&["1", "5"].map(String::from).into());
        assert_eq!((s["1"], s["5"]), (RAMP[0], RAMP[4]));
        let chosen = ColourFill {
            by: "Condition".into(),
            colors: [("Crust".to_string(), [1, 2, 3]), (String::new(), [9, 9, 9])].into(),
            legend: None,
        };
        let c = chosen.colours(&values);
        assert_eq!((c["Crust"], chosen.colour(&c, None)), ([1, 2, 3], [9, 9, 9]));
    }
}
