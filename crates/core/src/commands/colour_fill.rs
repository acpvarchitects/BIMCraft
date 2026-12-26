//! `colour_fill`: a view's colour fill of a category by one of its fields, and its legend ([`crate::graphics::colour_fill`]).

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{R, absent, bad, category, colour, flag, not_dependent, set_graphics, string, view_param, view_title};
use crate::engine::Session;
use crate::geom::P2;
use crate::graphics::colour_fill::{self, ColourFill, MAX_COLOURS};
use crate::graphics::{self, Graphics, Group, Look};
use crate::model::{Element, Id, Model, View3D};
use crate::survey_area::decay_summary::metric;

/// What view `view` draws of `category`, which its legend lists: a section's or an elevation's survey areas, those on the
/// faces it sees; of anything else, what it shows.
pub(crate) fn drawn(m: &Model, view: Id, category: &str) -> BTreeSet<Id> {
    if category == "surveyarea" && m.plan_level(view).is_some() {
        return crate::render::plan_survey_ids(m, view);
    }
    if category == "surveyarea" && m.section_geometry(view).is_some() {
        return crate::render::section_survey_ids(m, view, None, &|| false).unwrap_or_default();
    }
    let look = Look::of(m, view);
    let cut = look.section_box().filter(|_| {
        graphics::graphics_of(m, view).and_then(|g| {
            g.resolved(m).colour_fills.get(category).map(|fill| fill.is_decay_summary(category) || fill.is_crack_map(category))
        }) == Some(true)
    });
    m.elements
        .iter()
        .filter(|(id, e)| graphics::category_of(m, e) == category && look.shows(**id))
        .filter(|(_, e)| match e {
            Element::SurveyArea(a) => {
                cut.is_none_or(|bounds| m.survey_decal(a).iter().any(|tri| crate::view3d::triangle_in_box(tri, bounds)))
            }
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
        _ if m.plan_level(view).is_some() => {
            let ring = crate::render::crop_region(m, view).map_or_else(|| crate::render::plan_extent(m, view), |[lo, hi]| vec![lo, hi]);
            let lo = ring.iter().fold(P2(f64::MAX, f64::MIN), |a, q| P2(a.0.min(q.0), a.1.max(q.1)));
            if lo.is_finite() { lo } else { P2(0.0, 0.0) }
        }
        Some(Element::Section(_) | Element::Elevation(_) | Element::DetailView(_)) => match crate::render::crop_region(m, view) {
            // Each is drawn along its own line, a detail's too, whose region counts along its parent's.
            Some([_, hi]) => P2(0.0, hi.1),
            None => P2(0.0, crate::render::section_heights(m, view)[1] + tall),
        },
        _ => P2(10.0, 10.0),
    }
}

/// The category `p` names (`category`, survey areas unless it says), one a view colours by value.
fn category_param(c: &str, p: &Value) -> Result<String, String> {
    let cat = match string(c, p, "category")? {
        None => "surveyarea".to_string(),
        Some(t) => category(&t),
    };
    if !colour_fill::category(&cat) {
        return Err(bad(c, format!("`{cat}` is no category a view colours by value; it colours {}", colour_fill::categories().join(", "))));
    }
    Ok(cat)
}

/// The changes `p` asks of the colour fill of category `cat` in `fills`, made: `off`, or its field (`by`), its colours and
/// its legend, placed by default in view `view` (a view template's, with none, at 10 mm in).
pub(super) fn edit(
    c: &str,
    m: &Model,
    p: &Value,
    cat: &str,
    fills: &mut std::collections::BTreeMap<String, ColourFill>,
    view: Option<Id>,
) -> Result<(), String> {
    let fields = colour_fill::fields(m, cat);
    if flag(c, p, "off")? {
        fills.remove(cat);
        return Ok(());
    }
    if !["by", "colors", "legend"].iter().any(|k| p.get(*k).is_some()) {
        return Ok(());
    }
    let mut fill = fills.get(cat).cloned().unwrap_or_default();
    if let Some(by) = p.get("by") {
        let key = |n: &str| n.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        let found = by
            .as_str()
            .and_then(|given| {
                fields
                    .iter()
                    .find(|name| *name == given)
                    .or_else(|| fields.iter().find(|name| key(name) == key(given)))
                    .or_else(|| fields.iter().find(|name| *name == colour_fill::DECAY_FILL && key(given) == "decaysummary"))
            })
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
                            format!("`colors`: the colour of `{value}` is [r, g, b], each 0 to 255, or \"#rrggbb\", or null, not {given}"),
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
        // Kept where it stood, or placed.
        Some(Value::Bool(true)) if fill.legend.is_some() => {}
        Some(Value::Bool(true)) => {
            let rows = match view {
                Some(v) => colour_fill::legend(m, cat, &fill, &drawn(m, v, cat)).len(),
                None => 0,
            };
            fill.legend = Some(view.map_or(P2(10.0, 10.0), |v| default_corner(m, v, rows)));
        }
        Some(v) => {
            let at = serde_json::from_value::<[f64; 2]>(v.clone())
                .map_err(|_| bad(c, format!("`legend` is where its top left corner stands, [x, y] mm, or null, not {v}")))?;
            fill.legend = Some(P2(at[0], at[1]));
        }
    }
    fills.insert(cat.to_string(), fill);
    Ok(())
}

/// A view template's colour fill changed as `p` (the `template` command's `colour_fill`) asks: the `colour_fill` command's
/// parameters but `view`.
pub(super) fn edit_template(
    c: &str,
    m: &Model,
    p: &Value,
    fills: &mut std::collections::BTreeMap<String, ColourFill>,
) -> Result<(), String> {
    let Value::Object(o) = p else {
        return Err(bad(c, format!("`colour_fill` is {{category?, by?, colors?, legend?, off?}}, not {p}")));
    };
    if let Some(k) = o.keys().find(|k| !["category", "by", "colors", "legend", "off"].contains(&k.as_str())) {
        return Err(bad(c, format!("`colour_fill`: `{k}` isn't one of category, by, colors, legend, off")));
    }
    let cat = category_param(c, p)?;
    edit(c, m, p, &cat, fills, None)?;
    if let Some(f) = fills.get(&cat) {
        f.check("the template", &cat)?;
    }
    Ok(())
}

pub(super) fn colour_fill(s: &mut Session, p: &Value) -> R {
    let c = "colour_fill";
    let is_3d = matches!(p.get("view"), Some(Value::String(n)) if n.eq_ignore_ascii_case("{3D}") || n.eq_ignore_ascii_case("3D"));
    // The default 3D view is made when something first changes in it, as `graphics` makes it.
    let mut view = if is_3d { s.model.default_3d() } else { Some(view_param(c, &s.model, p, false)?) };
    let m = &s.model;
    let cat = category_param(c, p)?;
    let was = match view {
        Some(v) => graphics::graphics_of(m, v)
            .cloned()
            .ok_or_else(|| bad(c, format!("{} isn't a plan, a section, an elevation or a 3D view", view_title(m, v))))?,
        None => Graphics::default(),
    };
    let fields = colour_fill::fields(m, &cat);
    let mut g = was.clone();
    match was.controlled_by(m, Group::ColourFills) {
        // Following a template: its scheme is the template's; where the legend stands, the view's own.
        Some(name) => {
            let moves = matches!(p.get("legend"), Some(Value::Array(_)));
            if ["by", "colors", "off"].iter().any(|k| p.get(*k).is_some()) || (p.get("legend").is_some() && !moves) {
                return Err(bad(
                    c,
                    format!(
                        "its colour fills follow view template `{name}`; change the template, or `template: null` to stop following it"
                    ),
                ));
            }
            if moves {
                let template = m.view_templates.get(name).map(|t| &t.graphics.colour_fills).cloned().unwrap_or_default();
                let followed = graphics::followed_fills(&template, &was.colour_fills);
                if !followed.get(&cat).is_some_and(|f| f.legend.is_some()) {
                    return Err(bad(c, format!("view template `{name}` shows no legend of {cat}; turn it on there")));
                }
                // Its own fill of the category keeps its own scheme, for when it stops following; else it takes the template's.
                let own = was.colour_fills.get(&cat).cloned().or_else(|| followed.get(&cat).cloned()).unwrap_or_default();
                g.colour_fills.insert(cat.clone(), own);
                let mut legend_only = serde_json::Map::new();
                legend_only.insert("legend".into(), p["legend"].clone());
                edit(c, m, &Value::Object(legend_only), &cat, &mut g.colour_fills, view)?;
            }
        }
        None => edit(c, m, p, &cat, &mut g.colour_fills, view)?,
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
    let resolved = g.resolved(m);
    let fill: Option<&ColourFill> = resolved.colour_fills.get(&cat);
    let rows = match (fill, view) {
        (Some(f), Some(v)) => colour_fill::legend(m, &cat, f, &drawn(m, v, &cat)),
        _ => Vec::new(),
    };
    let none = m.language.word(bimcraft_i18n::msg!("None"));
    let summary = fill.is_some_and(|f| f.is_decay_summary(&cat));
    // Preserve the usual square centimetre precision outside the decay schedule.
    let m2 = |mm2: f64| if summary { metric(mm2 / 1e6) } else { (mm2 / 1e2).round() / 1e4 };
    let m3 = |mm3: f64| metric(mm3 / 1e9);
    let listed: Vec<Value> = rows
        .iter()
        .map(|r| {
            let mut row = json!({"value": r.value, "label": r.value.as_deref().unwrap_or(none), "color": r.color, "count": r.count, "area_m2": m2(r.area)});
            if let Some(group) = &r.decay {
                row["condition"] = json!(group.condition);
                row["severity"] = json!(group.severity);
                row["estimated_m3"] = json!(group.volume_mm3.map(m3));
            }
            if let Some(mm) = r.crack_length_mm {
                row["length_m"] = json!(metric(mm / 1000.));
            }
            row
        })
        .collect();
    let (count, area) = rows.iter().fold((0, 0.0), |(n, a), r| (n + r.count, a + r.area));
    let mut result = json!({
        "view": view, "name": view.and_then(|v| m.view_name(v)).unwrap_or("{3D}"), "category": cat,
        "colour_fill": fill, "available": fields, "rows": listed, "count": count, "area_m2": m2(area),
    });
    if fill.is_some_and(|f| f.is_crack_map(&cat)) {
        result["length_m"] = json!(metric(rows.iter().filter_map(|row| row.crack_length_mm).fold(0.0, |sum, mm| sum + mm) / 1000.));
    }
    if summary {
        let volume: Option<f64> = rows.iter().map(|row| row.decay.as_ref()?.volume_mm3).sum();
        result["estimated_m3"] = json!(volume.filter(|_| count != 0).map(m3));
    }
    Ok(result)
}
