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
    pub(crate) crack_length_mm: Option<f64>,
    pub(crate) decay: Option<DecayGroup>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DecayGroup {
    pub condition: String,
    pub severity: Option<u8>,
    pub volume_mm3: Option<f64>,
}

/// A scheme rather than an element field. Parentheses are forbidden in project parameter names,
/// so a parameter named "Decay Summary" can never take over this fill, even after a later edit.
pub(crate) const DECAY_FILL: &str = bimcraft_i18n::msg!("Decay Summary (Parts)");

/// Colour fill choices for the command, the view and its template.
pub fn fields(m: &Model, category: &str) -> Vec<String> {
    let mut names: Vec<_> = crate::schedule::fields(m, category).into_iter().map(|(name, _)| name).collect();
    if category == "surveyarea" {
        names.push(DECAY_FILL.into());
    }
    names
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

/// How many colours a value too close to one taken may step to: 36 hues, 10 degrees apart, in four bands of lightness.
const STEPS: usize = 144;

/// Step colour `k`, of [`STEPS`]: a hue seven steps of 10 degrees on from the last, strong, at a lightness of its band's.
fn step(k: usize) -> [u8; 3] {
    let hue = (k * 7 % 36) as f64 * 10.0;
    let (s, l) = (0.85, [0.45, 0.70, 0.28, 0.85][k / 36 % 4]);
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

/// Colour `c` in CIELAB (D65): lightness, then the two axes of hue.
fn lab([r, g, b]: [u8; 3]) -> [f64; 3] {
    let lin = |v: u8| {
        let c = f64::from(v) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (lin(r), lin(g), lin(b));
    let (x, y, z) = (
        (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047,
        0.2126 * r + 0.7152 * g + 0.0722 * b,
        (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883,
    );
    let f = |t: f64| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Whether two colours are too alike to tell apart in a legend at a glance: near in CIELAB, or of one hue (within 22
/// degrees) and about as light, both strong enough to have a hue; a pure blue and a dark one read alike, though their
/// distance in CIELAB is large.
pub fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    let (p, q) = (lab(a), lab(b));
    let distance = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
    let chroma = |c: &[f64; 3]| c[1].hypot(c[2]);
    let hue = |c: &[f64; 3]| c[2].atan2(c[1]).to_degrees();
    let turn = (hue(&p) - hue(&q)).rem_euclid(360.0);
    let apart = turn.min(360.0 - turn);
    distance < 20.0 || (chroma(&p) > 25.0 && chroma(&q) > 25.0 && apart < 22.0 && (p[0] - q[0]).abs() < 15.0)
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
    pub(crate) fn is_decay_summary(&self, category: &str) -> bool {
        category == "surveyarea" && self.by == DECAY_FILL
    }

    pub(crate) fn is_crack_map(&self, category: &str) -> bool {
        category == "surveyarea" && crate::survey_area::CRACK_FIELDS.contains(&self.by.as_str())
    }

    /// What's wrong with it, if anything, as category `category`'s of view `who`: a field's name, no more colours than one
    /// holds, a legend's corner within the model's reach. That the field is one the category has is the command's to check:
    /// a field no element holds colours every one as not set.
    pub fn check(&self, who: &str, category: &str) -> Result<(), String> {
        if self.by.trim().is_empty() || self.by.chars().count() > MAX_TEXT {
            return Err(format!("{who}: its colour fill of {category} goes by a field's name, 1 to {MAX_TEXT} characters"));
        }
        // An observation's value adds " · " and one grade to the custom condition.
        let max_key = if self.is_decay_summary(category) { MAX_TEXT + 4 } else { MAX_TEXT };
        if self.colors.len() > MAX_COLOURS || self.colors.keys().any(|k| k.chars().count() > max_key) {
            return Err(format!(
                "{who}: its colour fill of {category} chooses up to {MAX_COLOURS} colours, each for a value of up to {max_key} characters"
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
            if let crate::survey_area::SurveyKind::Crack(crack) = &a.kind {
                match self.by.as_str() {
                    "Crack Width" => return crack.width_mm.map(|mm| format!("{mm} mm")),
                    "Crack Direction" => return crack.direction.as_deref().and_then(text),
                    "Crack Evolution" => return crack.evolution.as_deref().and_then(text),
                    "Observed On" => return crack.observed_on.clone(),
                    "Crack Length" => {
                        return m.face_chart(a.host, a.face).map(|chart| {
                            // The key and its colour follow the displayed millimetre. Totals sum the original measurements.
                            let length = chart.path_length(&a.outline).round() / 1000.;
                            format!("{length} m")
                        });
                    }
                    _ => {}
                }
            }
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

    /// The colour of each of `values` (the project's), as the module's notes say, the view's own where it chose one; and
    /// told apart: taken in the legend's order, a value whose own colour is close to one taken before it ([`close`]) steps
    /// on to the first of [`STEPS`] colours, from its text's place among them, that isn't. Every view of the project has the same values, so the
    /// same colours. A severity keeps its ramp, which reads in order.
    pub fn colours(&self, values: &BTreeSet<String>) -> BTreeMap<String, [u8; 3]> {
        let mut out = BTreeMap::new();
        // What is taken already: the grey of no value, and the colours the view chose.
        let mut taken: Vec<[u8; 3]> = vec![self.colors.get("").copied().unwrap_or(NOT_SET)];
        taken.extend(self.colors.iter().filter(|(v, _)| !v.is_empty() && values.contains(*v)).map(|(_, c)| *c));
        let severity = is_severity(&self.by);
        let mut ordered: Vec<&String> = values.iter().filter(|v| !self.colors.contains_key(*v)).collect();
        ordered.sort_by(|a, b| {
            let (p, q) = (self.place(&Some((*a).clone())), self.place(&Some((*b).clone())));
            p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)).then_with(|| crate::schedule::natural_text(&p.2, &q.2)).then_with(|| a.cmp(b))
        });
        for v in ordered {
            if severity && let Some(c) = v.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|k| RAMP.get(k)) {
                taken.push(*c);
                out.insert(v.clone(), *c);
                continue;
            }
            // Its own colour first (a decay term's, else its text's slot of the palette), then the steps on from its text's.
            let own = decay_of(v).and_then(Decay::colour).unwrap_or_else(|| palette(hashed(v)));
            let from = hashed(v) * 2;
            let candidates = std::iter::once(own).chain((0..STEPS).map(|i| step((from + i) % STEPS)));
            let c = candidates.into_iter().find(|c| taken.iter().all(|t| !close(*c, *t))).unwrap_or(own);
            taken.push(c);
            out.insert(v.clone(), c);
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
    fn place(&self, value: &Option<String>) -> (usize, f64, String) {
        let Some(v) = value else { return (3, 0.0, String::new()) };
        if let Some(k) = Decay::NAMED.iter().position(|d| d.label() == v) {
            return (0, k as f64, String::new());
        }
        let number = match self.by.as_str() {
            "Crack Width" => v.strip_suffix(" mm"),
            "Crack Length" => v.strip_suffix(" m"),
            _ => None,
        }
        .unwrap_or(v);
        match number.parse::<f64>() {
            Ok(n) if n.is_finite() => (1, n, String::new()),
            _ => (2, 0.0, v.clone()),
        }
    }
}

/// The colour of each element of category `category` in project `m` that colour fill `fill` gives a colour to, and the
/// value each holds: every one in the project, so that a value's colour is the same in every view.
pub fn coloured(m: &Model, category: &str, fill: &ColourFill) -> BTreeMap<Id, (Option<String>, [u8; 3])> {
    let mut rooms = None;
    let measured = fill.is_decay_summary(category).then(|| m.derived.decay_summary.get(m));
    let held: Vec<(Id, Option<String>)> = m
        .elements
        .iter()
        .filter(|(_, e)| super::category_of(m, e) == category)
        .filter(|(_, e)| {
            !fill.is_crack_map(category)
                || matches!(e, Element::SurveyArea(a) if matches!(a.kind, crate::survey_area::SurveyKind::Crack(_)))
        })
        .map(|(id, e)| {
            let value = match &measured {
                Some(observations) => observations.rows.get(id).map(|row| row.value()),
                None => fill.value(m, *id, e, &mut rooms),
            };
            (*id, value)
        })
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
    let measured = fill.is_decay_summary(category).then(|| m.derived.decay_summary.get(m));
    let mut rows: BTreeMap<Option<String>, LegendRow> = BTreeMap::new();
    for id in ids {
        let Some((value, color)) = all.get(id) else { continue };
        let observation = match &measured {
            Some(observations) => {
                let Some(row) = observations.rows.get(id) else { continue };
                Some(row)
            }
            None => None,
        };
        let row = rows.entry(value.clone()).or_insert_with(|| LegendRow {
            value: value.clone(),
            color: *color,
            count: 0,
            area: 0.0,
            crack_length_mm: fill.is_crack_map(category).then_some(0.0),
            decay: observation.map(|o| DecayGroup { condition: o.condition.clone(), severity: o.severity, volume_mm3: Some(0.0) }),
        });
        row.count += 1;
        if let (Some(group), Some(o)) = (&mut row.decay, observation) {
            row.area += o.area_mm2;
            group.volume_mm3 = group.volume_mm3.zip(o.volume_mm3).map(|(sum, volume)| sum + volume);
        } else if let Some(Element::SurveyArea(a)) = m.elements.get(*id) {
            if let Some(length) = &mut row.crack_length_mm {
                if let Some(chart) = m.face_chart(a.host, a.face) {
                    *length += chart.path_length(&a.outline);
                }
            } else {
                row.area += m.survey_resolved(a).net;
            }
        }
    }
    let mut out: Vec<LegendRow> = rows.into_values().collect();
    out.sort_by(|a, b| {
        if let (Some(x), Some(y)) = (&a.decay, &b.decay) {
            return x
                .condition
                .to_lowercase()
                .cmp(&y.condition.to_lowercase())
                .then_with(|| x.condition.cmp(&y.condition))
                .then_with(|| x.severity.unwrap_or(u8::MAX).cmp(&y.severity.unwrap_or(u8::MAX)));
        }
        let (p, q) = (fill.place(&a.value), fill.place(&b.value));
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

    #[test]
    fn the_colours_of_one_colour_fill_are_told_apart() {
        let fill = ColourFill { by: "Condition".into(), ..ColourFill::default() };
        let mut values: BTreeSet<String> = Decay::NAMED.iter().map(|d| d.label().to_string()).collect();
        values.extend(["Our own", "Another of ours", "Plaster loss"].map(String::from));
        let c = fill.colours(&values);
        let all: Vec<(&String, [u8; 3])> = c.iter().map(|(v, c)| (v, *c)).collect();
        for (i, (v, a)) in all.iter().enumerate() {
            assert!(!close(*a, NOT_SET), "{v} {a:?} reads as no value");
            for (w, b) in &all[i + 1..] {
                assert!(!close(*a, *b), "{v} {a:?} and {w} {b:?} read alike");
            }
        }
        // Biological colonization and Crust, which a survey often has together, apart; and the same every time.
        assert!(!close(c["Biological colonization"], c["Crust"]));
        assert_eq!(c, fill.colours(&values));
        // A smaller survey keeps a term's own colour where nothing near it is taken.
        let few = fill.colours(&["Crust", "Graffiti"].map(String::from).into());
        assert_eq!(few["Crust"], Decay::Crust.colour().unwrap());
    }
}
