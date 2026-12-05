//! Survey areas as sections and elevations see them, and the legends of a view's colour fills.
//!
//! A survey area is drawn where the view sees its host's face (turned toward it, past its line and short of its far clip,
//! in its crop) as a filled outline over the model's picture and its cut, under the view's regions and annotation. Its
//! fill is the grey of no value until the view colours it ([`crate::graphics::colour_fill`]); its outline is its category's
//! projection pen. Not yet: what stands in front of the face, past the line, doesn't hide the area, which is drawn over it.

use std::collections::BTreeSet;

use bimcraft_i18n::msg;

use super::{Drawing, INK, PAPER, Part, Prim, Rgb};
use crate::font;
use crate::geom::P2;
use crate::graphics::Look;
use crate::graphics::colour_fill::{self, ColourFill, NOT_SET};
use crate::model::{Element, Id, Model, Section};
use crate::styles::BY_CATEGORY;

/// The survey areas section or elevation `v` sees, as `look` shows them, drawn into `d` (in `v`'s own millimetres): each
/// filled and outlined. What it drew.
pub(super) fn areas(d: &mut Drawing, m: &Model, v: &Section, look: &Look) -> BTreeSet<Id> {
    let mut drawn = BTreeSet::new();
    let [r, g, b] = NOT_SET;
    for (id, e) in &m.elements {
        let Element::SurveyArea(a) = e else { continue };
        if !look.shows(*id) {
            continue;
        }
        let rings = m.survey_in_section(a, v);
        if rings.is_empty() {
            continue;
        }
        let px: Vec<Vec<(f32, f32)>> = rings.iter().map(|ring| ring.iter().map(|q| d.view.px(*q)).collect()).collect();
        d.own(Some(*id));
        d.part(Part::Projection);
        d.push(Prim::Fill { rings: px.clone(), color: Rgb(r, g, b) });
        for ring in px {
            d.stroke(ring, BY_CATEGORY, INK, None, true);
        }
        drawn.insert(*id);
    }
    d.own(None);
    drawn
}

/// The legends of view `view`'s colour fills that stand somewhere, drawn into `d`: each at its corner (`at` turns a legend's
/// place into the drawing's pixels), a title, the field it goes by, and a row for each value among what `drawn` says the view
/// draws of its category, a swatch of its colour beside it. Laid out as annotation is (`d.k`), no smaller than on paper and
/// no more than twice that, so a canvas zoomed far in or out still reads it.
pub(super) fn legends(d: &mut Drawing, m: &Model, view: Id, at: &dyn Fn(&Drawing, P2) -> (f32, f32), drawn: &dyn Fn(&str) -> BTreeSet<Id>) {
    let Some(g) = crate::graphics::graphics_of(m, view) else { return };
    for (category, fill) in &g.colour_fills {
        let Some(corner) = fill.legend else { continue };
        let rows = colour_fill::legend(m, category, fill, &drawn(category));
        key(d, m, fill, &rows, at(d, corner));
    }
}

/// A legend's title and the name of each of its rows, as it letters them.
fn lettered(m: &Model, fill: &ColourFill, rows: &[colour_fill::LegendRow]) -> (String, Vec<String>) {
    let none = m.language.word(msg!("None")).to_string();
    let names = rows.iter().map(|r| r.value.as_deref().map_or_else(|| none.clone(), |v| m.language.word(v).to_string())).collect();
    (m.language.word(&fill.by).to_string(), names)
}

/// How wide and tall a legend of `rows` is, px, laid out at `k` (annotation's size, held to 1 to 2).
fn size(m: &Model, fill: &ColourFill, rows: &[colour_fill::LegendRow], k: f32) -> (f32, f32) {
    let k = k.clamp(1.0, 2.0);
    let (pad, text, pitch, swatch) = (8.0 * k, 10.0 * k, 18.0 * k, 22.0 * k);
    let (title, names) = lettered(m, fill, rows);
    let widest = names.iter().map(|t| font::width(t, text)).fold(0.0, f32::max);
    ((swatch + pad + widest).max(font::width(&title, text)) + 2.0 * pad, 2.0 * pad + pitch * (rows.len() + 1) as f32)
}

/// The box section or elevation `view`'s legends take, in its own mm, at `scale` px per mm with annotation laid out at `k`:
/// what fitting the view takes in with what it shows. None where it places none.
pub(super) fn legends_box(m: &Model, view: Id, scale: f64, k: f32) -> Option<[P2; 2]> {
    let g = crate::graphics::graphics_of(m, view)?;
    let boxes = g.colour_fills.iter().filter_map(|(category, fill)| {
        let corner = fill.legend?;
        let rows = colour_fill::legend(m, category, fill, &crate::commands::colour_fill::drawn(m, view, category));
        let (w, h) = size(m, fill, &rows, k);
        Some([P2(corner.0, corner.1 - f64::from(h) / scale), P2(corner.0 + f64::from(w) / scale, corner.1)])
    });
    boxes.reduce(|[a, b], [c, e]| [P2(a.0.min(c.0), a.1.min(c.1)), P2(b.0.max(e.0), b.1.max(e.1))])
}

/// How far right and down from the picture's top left corner 3D view `view`'s legends reach, px of a picture at paper size:
/// the room fitting the view leaves them. Each as tall as a row for every value its category holds in the project, so the
/// room is the same whatever the view shows.
pub fn legends_reach_3d(m: &Model, view: Id) -> (f64, f64) {
    let Some(g) = crate::graphics::graphics_of(m, view) else { return (0.0, 0.0) };
    let k = crate::sheet::DENSITY;
    g.colour_fills
        .iter()
        .filter_map(|(category, fill)| {
            let corner = fill.legend?;
            let all: BTreeSet<Id> = colour_fill::coloured(m, category, fill).into_keys().collect();
            let (w, h) = size(m, fill, &colour_fill::legend(m, category, fill, &all), 1.0);
            Some((corner.0 * k + f64::from(w), corner.1 * k + f64::from(h)))
        })
        .fold((0.0, 0.0), |(a, b), (w, h)| (f64::max(a, w), f64::max(b, h)))
}

/// One legend, its top left corner at `(x, y)` px.
fn key(d: &mut Drawing, m: &Model, fill: &ColourFill, rows: &[colour_fill::LegendRow], (x, y): (f32, f32)) {
    let k = d.k.clamp(1.0, 2.0);
    let (pad, text, pitch, swatch) = (8.0 * k, 10.0 * k, 18.0 * k, (22.0 * k, 12.0 * k));
    let (title, names) = lettered(m, fill, rows);
    let (width, height) = size(m, fill, rows, d.k);
    let frame = vec![(x, y), (x + width, y), (x + width, y + height), (x, y + height)];
    // The view's own, no element's: nothing a click picks.
    d.own(None);
    d.part(Part::Projection);
    d.push(Prim::Fill { rings: vec![frame.clone()], color: PAPER });
    d.push(Prim::Line { pts: frame, width: k, color: INK, dash: None, closed: true });
    // Lettering is laid out about its middle: each text from its left end.
    let left = |d: &mut Drawing, t: &str, x: f32, y: f32| d.text(t, (x + font::width(t, text) / 2.0, y), text, INK);
    left(d, &title, x + pad, y + pad + pitch / 2.0);
    for (n, (row, name)) in rows.iter().zip(&names).enumerate() {
        let mid = y + pad + pitch * (n as f32 + 1.5);
        let (sx, sy) = (x + pad, mid - swatch.1 / 2.0);
        let ring = vec![(sx, sy), (sx + swatch.0, sy), (sx + swatch.0, sy + swatch.1), (sx, sy + swatch.1)];
        let [r, g, b] = row.color;
        d.push(Prim::Fill { rings: vec![ring.clone()], color: Rgb(r, g, b) });
        d.push(Prim::Line { pts: ring, width: k, color: INK, dash: None, closed: true });
        left(d, name, sx + swatch.0 + pad, mid);
    }
    d.own(None);
}
