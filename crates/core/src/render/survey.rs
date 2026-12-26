//! Survey areas as sections and elevations see them, and the legends of a view's colour fills.
//!
//! A survey area is drawn where the view sees its host's face (turned toward it, past its line and short of its far clip,
//! in its crop) as a filled outline over the model's picture and its cut, under the view's regions and annotation. Its
//! fill is the grey of no value until the view colours it ([`crate::graphics::colour_fill`]); its outline is its category's
//! projection pen. What stands in front of the face past the line hides the area as it hides the face's own lines, the
//! area clipped to what is left of it ([`Model::survey_seen`]): the same triangles the picture draws, in space, so the
//! drawing, its SVG, PDF and DXF agree with the picture.

pub(super) mod plan;

use std::collections::BTreeSet;

use bimcraft_i18n::msg;

use super::{Drawing, INK, PAPER, Part, Prim, Rgb, SectionWork, View, section_camera};
use crate::font;
use crate::geom::P2;
use crate::graphics::Look;
use crate::graphics::colour_fill::{self, ColourFill, NOT_SET};
use crate::model::{Element, Id, Model, Section};
use crate::styles::BY_CATEGORY;
use crate::survey_area::{Frame, Seen, SurveyKind};
use crate::view3d::{P3, Scene};

/// The triangles in space that may hide a view's face markings, each with its element ([`hiding`]).
#[derive(Default)]
pub(super) struct Hiding {
    pub(super) solids: Vec<(Id, [P3; 3])>,
    pub(super) covers: Vec<super::face_linework::Cover>,
    pub(super) drawings: Vec<super::face_linework::Prepared>,
    pub(super) photos: Vec<Prim>,
}

/// The section or elevation's opaque triangles where they can hide a survey area or face linework. Each carries its owner;
/// triangles wholly before the view line or outside the markings' bounds are discarded. None when cancelled.
pub(super) fn hiding(m: &Model, w: &SectionWork, id: Id, view: View, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Hiding> {
    let Some(v) = m.section_geometry(id) else { return Some(Hiding::default()) };
    let look = Look::of(m, id);
    let mut has_cracks = false;
    let mut boxes: Vec<[P2; 2]> = m
        .elements
        .iter()
        .filter(|(id, _)| look.shows(**id))
        .filter_map(|(_, e)| {
            let Element::SurveyArea(a) = e else { return None };
            let rings = m.survey_in_section(a, &v);
            let mut pts = rings.iter().flatten();
            let first = *pts.next()?;
            has_cracks |= matches!(a.kind, SurveyKind::Crack(_));
            Some(pts.fold([first, first], |[lo, hi], q| [P2(lo.0.min(q.0), lo.1.min(q.1)), P2(hi.0.max(q.0), hi.1.max(q.1))]))
        })
        .collect();
    let drawings = super::face_linework::prepare(m, &v, &look, crate::graphics::scale_of(m, id), cancelled)?;
    boxes.extend(drawings.iter().map(|drawing| drawing.bounds));
    let has_photos = super::face_image::visible(m, &look).next().is_some();
    if boxes.is_empty() && !has_photos {
        return Some(Hiding::default());
    }
    let Some((cam, clip)) = section_camera(m, id, view) else { return Some(Hiding::default()) };
    let scene = Scene::section_cancellable(
        m,
        (&w.solids, &w.ranges, &w.placed, &w.boxes),
        (&cam, &clip, super::section_fine_of(m, id, view)),
        &look,
        cancelled,
    )?;
    let photos = if has_photos { scene.section_face_images(m, view, &cam, &clip, &look, cancelled)? } else { Vec::new() };
    let frame = Frame::of(&v);
    let solids: Vec<_> = scene
        .opaque_in_section(&look)
        .filter(|(owner, _)| !matches!(m.elements.get(*owner), Some(Element::SurveyArea(_) | Element::FaceLinework(_))))
        .filter(|(_, t)| {
            if t.iter().all(|p| frame.past(*p) < 0.0) {
                return false;
            }
            let seen = t.map(|p| frame.seen(p));
            let (lo, hi) =
                seen.iter().fold((seen[0], seen[0]), |(lo, hi), q| (P2(lo.0.min(q.0), lo.1.min(q.1)), P2(hi.0.max(q.0), hi.1.max(q.1))));
            boxes.iter().any(|[a, b]| lo.0 <= b.0 && a.0 <= hi.0 && lo.1 <= b.1 && a.1 <= hi.1)
        })
        .collect();
    let covers = if has_cracks || !drawings.is_empty() { super::face_linework::covers(&frame, &solids) } else { Vec::new() };
    (!cancelled()).then_some(Hiding { solids, covers, drawings, photos })
}

/// The survey areas section or elevation `v` sees, as `look` shows them, drawn into `d` (in `v`'s own millimetres): each
/// filled and outlined where what `hiding` puts in front of its face leaves it seen ([`Model::survey_seen`]). What it
/// drew: each area the view sees, hidden or not, as its legend counts them.
pub(super) fn areas(d: &mut Drawing, m: &Model, v: &Section, look: &Look, hiding: &Hiding) -> BTreeSet<Id> {
    let mut drawn = BTreeSet::new();
    let mut cracks = Vec::new();
    for (id, e) in &m.elements {
        let Element::SurveyArea(a) = e else { continue };
        if !look.shows(*id) {
            continue;
        }
        if matches!(a.kind, SurveyKind::Crack(_)) {
            cracks.push((*id, a));
            continue;
        }
        let Some(seen) = m.survey_seen(a, v, &hiding.solids) else { continue };
        drawn.insert(*id);
        paint_area(d, *id, &seen);
    }
    // Paint the strokes above all the fills, retaining the order within each layer.
    for (id, a) in cracks {
        let Some(seen) = m.crack_seen(a, v, &hiding.covers) else { continue };
        drawn.insert(id);
        paint_area(d, id, &seen);
    }
    d.own(None);
    drawn
}

fn paint_area(d: &mut Drawing, id: Id, seen: &Seen) {
    if seen.fill.is_empty() && seen.lines.is_empty() {
        return;
    }
    let [r, g, b] = NOT_SET;
    let px = |ring: &[P2]| -> Vec<(f32, f32)> { ring.iter().map(|q| d.view.px(*q)).collect() };
    let fill: Vec<_> = seen.fill.iter().map(|r| px(r)).collect();
    let lines: Vec<_> = seen.lines.iter().map(|(line, closed)| (px(line), *closed)).collect();
    d.own(Some(id));
    d.part(Part::Projection);
    if !fill.is_empty() {
        d.push(Prim::Fill { rings: fill, color: Rgb(r, g, b) });
    }
    for (line, closed) in lines {
        d.stroke(line, BY_CATEGORY, INK, None, closed);
    }
}

/// The legends of view `view`'s colour fills that stand somewhere, drawn into `d`: each at its corner (`at` turns a legend's
/// place into the drawing's pixels), a title, the field it goes by, and a row for each value among what `drawn` says the view
/// draws of its category, a swatch of its colour beside it. Laid out as annotation is (`d.k`), no smaller than on paper and
/// no more than twice that, so a canvas zoomed far in or out still reads it.
pub(super) fn legends(d: &mut Drawing, m: &Model, view: Id, at: &dyn Fn(&Drawing, P2) -> (f32, f32), drawn: &dyn Fn(&str) -> BTreeSet<Id>) {
    let Some(g) = crate::graphics::graphics_of(m, view).map(|g| g.resolved(m)) else { return };
    for (category, fill) in &g.colour_fills {
        let Some(corner) = fill.legend else { continue };
        let rows = colour_fill::legend(m, category, fill, &drawn(category));
        let lo = at(d, corner);
        let hi = key(d, m, fill, &rows, lo);
        d.legend_frames.push(LegendBox { category: category.clone(), lo, hi });
    }
}

/// A floor plan only adds the legend for survey surfaces.
pub(super) fn plan_legend(d: &mut Drawing, m: &Model, view: Id, drawn: &BTreeSet<Id>) {
    if let Some((fill, corner)) = plan_fill(m, view) {
        let rows = colour_fill::legend(m, "surveyarea", &fill, drawn);
        key(d, m, &fill, &rows, d.view.px(corner));
    }
}

/// Where plan `view`'s survey legend stands at `scale` px per mm: two opposite corners of it, in the plan's mm. It reads
/// upright however the plan is turned, so those lie across from each other on the screen, not along the plan's axes.
pub(super) fn plan_legend_box(m: &Model, view: Id, scale: f64) -> Option<[P2; 2]> {
    let (fill, corner) = plan_fill(m, view)?;
    let rows = colour_fill::legend(m, "surveyarea", &fill, &super::plan_survey_ids(m, view));
    let (w, h) = size(m, &fill, &rows, 1.0);
    let across = P2(f64::from(w) / scale, -f64::from(h) / scale);
    Some([corner, corner + super::turn(across, -super::view_angle(m, view))])
}

/// Plan `view`'s colour fill of survey areas in force (its template's, where it follows one), and where its legend stands.
fn plan_fill(m: &Model, view: Id) -> Option<(ColourFill, P2)> {
    let fill = crate::graphics::graphics_of(m, view)?.resolved(m).colour_fills.get("surveyarea")?.clone();
    let corner = fill.legend?;
    Some((fill, corner))
}

/// Keep the same column widths for fitting, dragging and drawing. The usual fill has
/// just a title and names. A decay legend also aligns three columns of quantities.
struct Lettering {
    lines: Vec<[String; 4]>,
    widths: [f32; 4],
}

fn lettered(m: &Model, fill: &ColourFill, rows: &[colour_fill::LegendRow], k: f32) -> Lettering {
    let title = m.language.word(&fill.by).to_string();
    let mut lines = vec![[title, String::new(), String::new(), String::new()]];
    if rows.first().is_some_and(|row| row.crack_length_mm.is_some()) {
        lines[0][1] = m.language.word(msg!("Crack Length")).into();
        lines[0][3] = m.language.word(msg!("Count")).into();
    } else if rows.first().is_some_and(|row| row.decay.is_some()) {
        lines[0][1] = m.language.word(msg!("Area")).into();
        lines[0][2] = m.language.word(msg!("Estimated Volume")).into();
        lines[0][3] = m.language.word(msg!("Count")).into();
    }
    for r in rows {
        if let Some(mm) = r.crack_length_mm {
            let name = match (&*fill.by, &r.value) {
                ("Crack Length", Some(v)) => {
                    v.strip_suffix(" m").and_then(|n| n.parse::<f64>().ok()).map_or_else(|| v.clone(), |n| quantity(n, "m", 3))
                }
                (_, Some(v)) => v.clone(),
                (_, None) => m.language.word(msg!("None")).into(),
            };
            lines.push([name, quantity(mm / 1000., "m", 3), String::new(), r.count.to_string()]);
            continue;
        }
        let Some(group) = &r.decay else {
            let name = m.language.word(r.value.as_deref().unwrap_or(msg!("None")));
            lines.push([name.into(), String::new(), String::new(), String::new()]);
            continue;
        };
        let condition = m.language.word(&group.condition);
        let severity = m.language.word(msg!("Severity"));
        let grade = group.severity.map_or_else(|| "—".into(), |n| n.to_string());
        let (area, unit) = m.display.area(m.units, r.area);
        let volume = group.volume_mm3.map_or_else(
            || "—".into(),
            |v| {
                let (value, unit) = m.display.volume(m.units, v);
                quantity(value, unit, 3)
            },
        );
        lines.push([format!("{condition} · {severity} {grade}"), quantity(area, unit, 2), volume, r.count.to_string()]);
    }
    let mut widths = [0.0_f32; 4];
    for (n, line) in lines.iter().enumerate() {
        for (i, cell) in line.iter().enumerate() {
            if cell.is_empty() {
                continue;
            }
            let inset = if i > 0 {
                14.0 * k
            } else if n > 0 {
                30.0 * k
            } else {
                0.0
            };
            widths[i] = widths[i].max(font::width(cell, 10.0 * k) + inset);
        }
    }
    Lettering { lines, widths }
}

/// Keep ordinary quantities aligned, but give a smaller repair two significant digits
/// so it stays visible. Bound the label width even in very large project units.
fn quantity(value: f64, unit: &str, places: usize) -> String {
    let first = if value > 0.0 { (-value.log10().floor()) as usize } else { 0 };
    if first <= places {
        return format!("{value:.places$} {unit}");
    }
    if first > 8 {
        return format!("{value:.1e} {unit}");
    }
    let digits = first + 1;
    let number = format!("{value:.digits$}");
    format!("{} {unit}", number.trim_end_matches('0'))
}

impl Lettering {
    fn size(&self, k: f32) -> (f32, f32) {
        (self.widths.iter().sum::<f32>() + 16.0 * k, (16.0 + 18.0 * self.lines.len() as f32) * k)
    }
}

/// How wide and tall a legend of `rows` is, px, laid out at `k` (annotation's size, held to 1 to 2).
fn size(m: &Model, fill: &ColourFill, rows: &[colour_fill::LegendRow], k: f32) -> (f32, f32) {
    let k = k.clamp(1.0, 2.0);
    lettered(m, fill, rows, k).size(k)
}

/// Area legends include a face even when it is hidden. A crack needs at least one visible stroke.
/// Fitting already has the section work and bare bounds. The command needs them only if there are cracks.
pub(crate) fn section_survey_ids(
    m: &Model,
    id: Id,
    prepared: Option<(&SectionWork, [P2; 2])>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<BTreeSet<Id>> {
    let v = m.section_geometry(id)?;
    let look = Look::of(m, id);
    let mut ids = BTreeSet::new();
    let mut cracks = Vec::new();
    for (&owner, e) in &m.elements {
        let Element::SurveyArea(a) = e else { continue };
        if !look.shows(owner) {
            continue;
        }
        if matches!(a.kind, SurveyKind::Crack(_)) {
            cracks.push((owner, a));
        } else if !m.survey_in_section(a, &v).is_empty() {
            ids.insert(owner);
        }
    }
    if !cracks.is_empty() {
        let fresh;
        let (work, bounds) = match prepared {
            Some(pair) => pair,
            None => {
                fresh = SectionWork::new_cancellable(m, cancelled)?;
                (&fresh, super::section_bare(m, &fresh, id, cancelled)?)
            }
        };
        // Fit only the bare view. Fitting the legend here would ask for the same ids again.
        let view = super::fit(&bounds, 1600, 800, crate::graphics::scale_of(m, id));
        let foreground = hiding(m, work, id, view, cancelled)?;
        for (owner, a) in cracks {
            if cancelled() {
                return None;
            }
            if m.crack_seen(a, &v, &foreground.covers).is_some() {
                ids.insert(owner);
            }
        }
    }
    Some(ids)
}

/// The contents do not depend on the fit scale. Lettering and padding both scale linearly with annotation size.
pub(super) struct LegendSize {
    corner: P2,
    width: f32,
    height: f32,
}

pub(super) fn section_legends(
    m: &Model,
    work: &SectionWork,
    view: Id,
    bounds: [P2; 2],
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<LegendSize>> {
    let mut legends = Vec::new();
    let Some(g) = crate::graphics::graphics_of(m, view) else { return Some(legends) };
    for (category, fill) in &g.resolved(m).colour_fills {
        let Some(corner) = fill.legend else { continue };
        let ids = if category == "surveyarea" {
            section_survey_ids(m, view, Some((work, bounds)), cancelled)?
        } else {
            crate::commands::colour_fill::drawn(m, view, category)
        };
        let rows = colour_fill::legend(m, category, fill, &ids);
        let (width, height) = size(m, fill, &rows, 1.);
        legends.push(LegendSize { corner, width, height });
    }
    Some(legends)
}

/// The box the placed legends take at this candidate scale, in the view's own mm.
pub(super) fn legends_box(legends: &[LegendSize], scale: f64, k: f32) -> Option<[P2; 2]> {
    let k = k.clamp(1.0, 2.0);
    let boxes = legends.iter().map(|LegendSize { corner, width, height }| {
        [P2(corner.0, corner.1 - f64::from(height * k) / scale), P2(corner.0 + f64::from(width * k) / scale, corner.1)]
    });
    boxes.reduce(|[a, b], [c, e]| [P2(a.0.min(c.0), a.1.min(c.1)), P2(b.0.max(e.0), b.1.max(e.1))])
}

/// How far right and down from the picture's top left corner 3D view `view`'s legends reach, px of a picture at paper size:
/// the room fitting the view leaves them. Each as tall as a row for every value its category holds in the project, so the
/// room is the same whatever the view shows.
pub fn legends_reach_3d(m: &Model, view: Id) -> (f64, f64) {
    let Some(g) = crate::graphics::graphics_of(m, view).map(|g| g.resolved(m)) else { return (0.0, 0.0) };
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

/// A colour fill's legend as a drawing of its view lays it out: the category it keys, and its box, top left and bottom right,
/// px of the drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct LegendBox {
    pub category: String,
    pub lo: (f32, f32),
    pub hi: (f32, f32),
}

/// Whether view `view` is a 3D view, whose legends stand their mm of paper from its picture's corner: neither a plan nor a
/// section, an elevation or a detail view, which place theirs in the view.
fn over_a_picture(m: &Model, view: Id) -> bool {
    m.plan_level(view).is_none()
        && !matches!(m.elements.get(view), Some(Element::Section(_) | Element::Elevation(_) | Element::DetailView(_)))
}

/// Where drawing `d` of view `view` puts the top left of a legend standing at `corner`, px of `d`.
fn placed(m: &Model, view: Id, d: &Drawing, corner: P2) -> (f32, f32) {
    if over_a_picture(m, view) {
        let k = crate::sheet::DENSITY as f32;
        (corner.0 as f32 * k, corner.1 as f32 * k)
    } else {
        d.view.px(corner)
    }
}

/// The legends drawing `d` of view `view` lays out, as [`legends`] and [`plan_legend`] draw them: a plan's of survey areas
/// alone, any other's of each category it colours, in the order they are drawn.
pub fn legend_boxes(m: &Model, view: Id, d: &Drawing) -> Vec<LegendBox> {
    if !d.legend_frames.is_empty() {
        return d.legend_frames.clone();
    }
    let Some(g) = crate::graphics::graphics_of(m, view).map(|g| g.resolved(m)) else { return Vec::new() };
    let plan = m.plan_level(view).is_some();
    g.colour_fills
        .iter()
        .filter(|(category, _)| !plan || category.as_str() == "surveyarea")
        .filter_map(|(category, fill)| {
            let corner = fill.legend?;
            let rows = colour_fill::legend(m, category, fill, &crate::commands::colour_fill::drawn(m, view, category));
            let (w, h) = size(m, fill, &rows, d.k);
            let lo = placed(m, view, d, corner);
            Some(LegendBox { category: category.clone(), lo, hi: (lo.0 + w, lo.1 + h) })
        })
        .collect()
}

/// The legend under point `q` of drawing `d` of view `view`, px of `d`: of two, the one drawn over the other.
pub fn legend_at(m: &Model, view: Id, d: &Drawing, q: (f32, f32)) -> Option<LegendBox> {
    legend_boxes(m, view, d).into_iter().rev().find(|b| b.lo.0 <= q.0 && q.0 <= b.hi.0 && b.lo.1 <= q.1 && q.1 <= b.hi.1)
}

/// Where a legend stands whose box drawing `d` of view `view` lays with its top left at `top_left`, px of `d`: what
/// `colour_fill {legend}` takes to put it there. A 3D view's in mm of paper from its picture's corner, any other's in the view.
pub fn legend_corner(m: &Model, view: Id, d: &Drawing, (x, y): (f32, f32)) -> P2 {
    if over_a_picture(m, view) {
        let k = crate::sheet::DENSITY;
        P2(f64::from(x) / k, f64::from(y) / k)
    } else {
        d.view.mm((x, y))
    }
}

/// One legend, its top left corner at `(x, y)` px.
fn key(d: &mut Drawing, m: &Model, fill: &ColourFill, rows: &[colour_fill::LegendRow], (x, y): (f32, f32)) -> (f32, f32) {
    let k = d.k.clamp(1.0, 2.0);
    let (pad, text, pitch, swatch) = (8.0 * k, 10.0 * k, 18.0 * k, (22.0 * k, 12.0 * k));
    let lettering = lettered(m, fill, rows, k);
    let (width, height) = lettering.size(k);
    let frame = vec![(x, y), (x + width, y), (x + width, y + height), (x, y + height)];
    // The view's own, no element's: nothing a click picks.
    d.own(None);
    d.part(Part::Projection);
    d.push(Prim::Fill { rings: vec![frame.clone()], color: PAPER });
    d.push(Prim::Line { pts: frame, width: k, color: INK, dash: None, closed: true });
    let line = |d: &mut Drawing, cells: &[String; 4], inset: f32, mid: f32| {
        let mut edge = x + pad;
        for (i, (cell, width)) in cells.iter().zip(lettering.widths).enumerate() {
            edge += width;
            if !cell.is_empty() {
                let half = font::width(cell, text) / 2.0;
                let centre = if i == 0 { x + pad + inset + half } else { edge - half };
                d.text(cell, (centre, mid), text, INK);
            }
        }
    };
    line(d, &lettering.lines[0], 0.0, y + pad + pitch / 2.0);
    for (n, (row, cells)) in rows.iter().zip(lettering.lines.iter().skip(1)).enumerate() {
        let mid = y + pad + pitch * (n as f32 + 1.5);
        let (sx, sy) = (x + pad, mid - swatch.1 / 2.0);
        let ring = vec![(sx, sy), (sx + swatch.0, sy), (sx + swatch.0, sy + swatch.1), (sx, sy + swatch.1)];
        let [r, g, b] = row.color;
        d.push(Prim::Fill { rings: vec![ring.clone()], color: Rgb(r, g, b) });
        d.push(Prim::Line { pts: ring, width: k, color: INK, dash: None, closed: true });
        line(d, cells, swatch.0 + pad, mid);
    }
    d.own(None);
    (x + width, y + height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_decay_areas_and_volumes_remain_visible_in_the_legend() {
        let model = Model::new("Survey");
        let fill = ColourFill { by: colour_fill::DECAY_FILL.into(), colors: Default::default(), legend: None };
        let row = |area, volume_mm3| colour_fill::LegendRow {
            value: None,
            color: [0; 3],
            count: 1,
            area,
            crack_length_mm: None,
            decay: Some(colour_fill::DecayGroup { condition: "Crust".into(), severity: Some(2), volume_mm3 }),
        };
        // A 100 mm square, 5 mm deep, and a 50 mm square with unknown depth.
        let rows = [row(10000., Some(50000.)), row(2500., None), row(1000000., Some(20000000.)), row(1., Some(0.5))];
        let lines = lettered(&model, &fill, &rows, 1.).lines;
        assert_eq!(&lines[1][1..3], ["0.01 m²", "0.00005 m³"]);
        assert_eq!(&lines[2][1..3], ["0.0025 m²", "—"]);
        assert_eq!(&lines[3][1..3], ["1.00 m²", "0.020 m³"]);
        assert_eq!(&lines[4][1..3], ["0.000001 m²", "5.0e-10 m³"]);
        assert_eq!(quantity(0., "ft³", 3), "0.000 ft³");
    }
}
