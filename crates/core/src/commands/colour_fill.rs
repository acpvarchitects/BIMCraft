//! `colour_fill`: a view's colour fill of a category by one of its fields, and its legend ([`crate::graphics::colour_fill`]).

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{R, absent, bad, category, colour, flag, not_dependent, set_graphics, string, view_param, view_title};
use crate::engine::Session;
use crate::geom::P2;
use crate::graphics::colour_fill::{self, ColourFill, MAX_COLOURS};
use crate::graphics::{self, Graphics, Look};
use crate::model::{Element, Id, Model, View3D};

/// What view `view` draws of `category`, which its legend lists: a section's or an elevation's survey areas, those on the
/// faces it sees; of anything else, what it shows.
pub(crate) fn drawn(m: &Model, view: Id, category: &str) -> BTreeSet<Id> {
    if category == "surveyarea" && matches!(m.elements.get(view), Some(Element::Level(_) | Element::PlanView(_))) {
        return crate::render::plan_survey_ids(m, view);
    }
    let look = Look::of(m, view);
    let section = m.section_geometry(view);
    m.elements
        .iter()
        .filter(|(id, e)| graphics::category_of(m, e) == category && look.shows(**id))
        .filter(|(_, e)| match (e, &section) {
            (Element::SurveyArea(a), Some(v)) => !m.survey_in_section(a, v).is_empty(),
            _ => true,
        })
        .map(|(id, _)| *id)
        .collect()
}

/// Where a legend placed with `legend: true` stands in view `view`, `rows` rows tall: a section's or an elevation's over
/// what it shows, its bottom a little above the highest of it, at its start; a plan's at its crop's top left or else its
/// extent's; a 3D view's 10 mm of paper in from its picture's corner.
fn default_corner(m: &Model, view: Id, rows: usize) -> P2 {
    // How tall it is, mm in the model: its rows and its title, laid out in px of a sheet at the view's scale.
    let tall = (16.0 + 18.0 * (rows + 1) as f64 + 8.0) / crate::sheet::DENSITY * graphics::scale_of(m, view);
    match m.elements.get(view) {
        Some(Element::Section(_) | Element::Elevation(_) | Element::DetailView(_)) => match crate::render::crop_region(m, view) {
            Some([lo, hi]) => P2(lo.0, hi.1),
            None => P2(0.0, crate::render::section_heights(m, view)[1] + tall),
        },
        Some(Element::Level(_) | Element::PlanView(_)) => {
            let ring = crate::render::crop_region(m, view).map_or_else(|| crate::render::plan_extent(m, view), |[lo, hi]| vec![lo, hi]);
            let lo = ring.iter().fold(P2(f64::MAX, f64::MIN), |a, q| P2(a.0.min(q.0), a.1.max(q.1)));
            if lo.is_finite() { lo } else { P2(0.0, 0.0) }
        }
        _ => P2(10.0, 10.0),
    }
}

pub(super) fn colour_fill(s: &mut Session, p: &Value) -> R {
    let c = "colour_fill";
    let is_3d = matches!(p.get("view"), Some(Value::String(n)) if n.eq_ignore_ascii_case("{3D}") || n.eq_ignore_ascii_case("3D"));
    // The default 3D view is made when something first changes in it, as `graphics` makes it.
    let mut view = if is_3d { s.model.default_3d() } else { Some(view_param(c, &s.model, p, false)?) };
    let m = &s.model;
    let cat = match string(c, p, "category")? {
        None => "surveyarea".to_string(),
        Some(t) => category(&t),
    };
    if !colour_fill::category(&cat) {
        return Err(bad(c, format!("`{cat}` is no category a view colours by value; it colours {}", colour_fill::categories().join(", "))));
    }
    let was = match view {
        Some(v) => graphics::graphics_of(m, v)
            .cloned()
            .ok_or_else(|| bad(c, format!("{} isn't a plan, a section, an elevation or a 3D view", view_title(m, v))))?,
        None => Graphics::default(),
    };
    let fields: Vec<String> = crate::schedule::fields(m, &cat).into_iter().map(|(n, _)| n).collect();
    let mut g = was.clone();
    if flag(c, p, "off")? {
        g.colour_fills.remove(&cat);
    } else if ["by", "colors", "legend"].iter().any(|k| p.get(*k).is_some()) {
        let mut fill = g.colour_fills.get(&cat).cloned().unwrap_or_default();
        if let Some(by) = p.get("by") {
            let key = |n: &str| n.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
            let found = by
                .as_str()
                .and_then(|given| fields.iter().find(|n| key(n) == key(given)))
                .ok_or_else(|| bad(c, format!("`by`: a {cat} is coloured by one of its fields, not {by}: {}", fields.join(", "))))?;
            if *found != fill.by {
                fill.colors.clear();
            }
            fill.by = found.clone();
        }
        if fill.by.is_empty() {
            return Err(bad(c, format!("a colour fill needs `by`, the field it colours by: {}", fields.join(", "))));
        }
        match p.get("colors") {
            None => {}
            Some(Value::Null) => fill.colors.clear(),
            Some(Value::Object(chosen)) if chosen.len() <= MAX_COLOURS => {
                for (value, given) in chosen {
                    if given.is_null() {
                        fill.colors.remove(value);
                    } else {
                        let rgb = colour(given).ok_or_else(|| {
                            bad(
                                c,
                                format!(
                                    "`colors`: the colour of `{value}` is [r, g, b], each 0 to 255, or \"#rrggbb\", or null, not {given}"
                                ),
                            )
                        })?;
                        fill.colors.insert(value.clone(), rgb);
                    }
                }
            }
            Some(v) => return Err(bad(c, format!("`colors` is {{value: colour | null, …}} of up to {MAX_COLOURS}, or null, not {v}"))),
        }
        match p.get("legend") {
            None => {}
            v if absent(v) => fill.legend = None,
            Some(Value::Bool(false)) => fill.legend = None,
            Some(Value::Bool(true)) => {
                let rows = match view {
                    Some(v) if !fill.by.is_empty() => colour_fill::legend(m, &cat, &fill, &drawn(m, v, &cat)).len(),
                    _ => 0,
                };
                fill.legend = Some(view.map_or(P2(10.0, 10.0), |v| default_corner(m, v, rows)));
            }
            Some(v) => {
                let at = serde_json::from_value::<[f64; 2]>(v.clone())
                    .map_err(|_| bad(c, format!("`legend` is where its top left corner stands, [x, y] mm, or null, not {v}")))?;
                fill.legend = Some(P2(at[0], at[1]));
            }
        }
        g.colour_fills.insert(cat.clone(), fill);
    }
    if g != was {
        if let Some(v) = view {
            not_dependent(c, m, v, "graphics")?;
        }
        g.check(m).map_err(|e| bad(c, e))?;
        let v = match view {
            Some(v) => v,
            None => s.model_mut().insert(Element::View3D(View3D::default_view())),
        };
        set_graphics(s.model_mut(), v, g.clone());
        view = Some(v);
    }
    let m = &s.model;
    let fill: Option<&ColourFill> = g.colour_fills.get(&cat);
    let rows = match (fill, view) {
        (Some(f), Some(v)) => colour_fill::legend(m, &cat, f, &drawn(m, v, &cat)),
        _ => Vec::new(),
    };
    let none = m.language.word(bimcraft_i18n::msg!("None"));
    // To the square centimetre, as an area's own is listed.
    let m2 = |mm2: f64| (mm2 / 1e2).round() / 1e4;
    let listed: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({"value": r.value, "label": r.value.as_deref().unwrap_or(none), "color": r.color, "count": r.count, "area_m2": m2(r.area)})
        })
        .collect();
    let (count, area) = rows.iter().fold((0, 0.0), |(n, a), r| (n + r.count, a + r.area));
    Ok(json!({
        "view": view, "name": view.and_then(|v| m.view_name(v)).unwrap_or("{3D}"), "category": cat,
        "colour_fill": fill, "available": fields, "rows": listed, "count": count, "area_m2": m2(area),
    }))
}
