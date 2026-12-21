//! Turn a measured patch into an ordinary division. The saved sketch is a snapshot of the survey.

use super::{AREA_EPS, Breakdown, ON_PLANE, signed_area, survey_plane};
use crate::divide::{self, Cut, Frame, MAX_LINE_POINTS, Recipe, THIN};
use crate::face::{FaceId, Surface};
use crate::model::{Element, Id, Model};
use crate::survey_area::SurveyArea;
use bimcraft_i18n::ui_msg;

/// Why the user cannot cut this share. The division itself still checks the complete solid on execution.
pub fn cut_reason(m: &Model, area: &SurveyArea, breakdown: &Breakdown, part: Id) -> Option<String> {
    let sketch = match survey_cut(m, area, breakdown, part) {
        Ok(cut) => cut,
        Err(reason) => return Some(reason),
    };
    // Only the single eligible share reaches this point. Let the same engine check depth,
    // skinny pieces and cuts enclosing the entire solid before enabling the action.
    let Some(Element::Part(target)) = m.elements.get(part) else { return Some("select a Part to cut".into()) };
    let recipe = Recipe { cuts: vec![sketch.into()], offsets: Vec::new() };
    m.part_solid(target).and_then(|solid| divide::divide(&solid, &recipe).map_err(|why| why.to_string())).err()
}

/// A sketch uses orthonormal coordinates seen from outside. A chart can run the other way
/// (the interior of a wall), or use horizontal distances on a slope. Convert through model space.
pub(crate) fn survey_cut(m: &Model, area: &SurveyArea, breakdown: &Breakdown, part: Id) -> Result<Cut, String> {
    let Some(Element::Part(target)) = m.elements.get(part) else {
        return Err(format!("select a Part to cut. Element {part} is not a Part"));
    };
    if target.host != area.host || target.excluded || !breakdown.shares.iter().any(|s| s.part == part) {
        return Err(format!("Part {part} does not cover this survey area on its host face"));
    }
    if target.parent.is_some() || target.division.is_some() || !m.part_divisions(part).is_empty() {
        return Err(ui_msg!("Select an undivided Part to preserve the existing division.").into());
    }
    if !area.holes.is_empty() {
        return Err(ui_msg!("A Part cut needs a single outline without holes.").into());
    }
    if area.outline.len() > MAX_LINE_POINTS {
        return Err(format!("simplify the survey outline to at most {MAX_LINE_POINTS} points before cutting"));
    }
    let tolerance = AREA_EPS.max(breakdown.net_mm2 * 1e-10);
    if breakdown.shares.len() != 1 || breakdown.uncovered_mm2 > tolerance {
        return Err(ui_msg!("The whole survey outline must lie on one exposed Part.").into());
    }

    let (chart, face) = survey_plane(m, area)?;
    // A clipped patch may have a hole, touch another layer or extend beyond a joined end.
    // The one-ring sketch must never silently include material outside the measured patch.
    if (signed_area(&area.outline).abs() * face.stretch - breakdown.net_mm2).abs() > tolerance {
        return Err(ui_msg!("The outline crosses an opening or a host edge. Keep the cut inside the face.").into());
    }
    if area.depth.is_some_and(|depth| depth < THIN) {
        return Err(format!("the survey depth must be at least {THIN} mm to cut a Part"));
    }
    if matches!(area.face, FaceId::Exterior | FaceId::Interior)
        && let (Some(depth), Some(thickness)) = (area.depth, m.part_thickness(target))
        && depth >= thickness
    {
        return Err(ui_msg!("The survey depth reaches through the Part. Use a smaller depth or clear it for a through cut.").into());
    }
    // Project the whole ring onto the same plane, even at a slab boundary shared with a void.
    let x = if face.normal[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let frame = Frame { origin: face.origin, x, normal: face.normal };
    let axes = frame.axes()?;
    let mut points = Vec::with_capacity(area.outline.len());
    for &uv in &area.outline {
        let world = match &chart.surface {
            Surface::Plan { pieces, .. } => {
                let (_, plane) = pieces.first().ok_or("the survey face has no plane")?;
                [uv.0, uv.1, plane.at(uv)]
            }
            _ => chart.point(uv),
        };
        let (point, distance) = axes.local(world);
        if distance.abs() > ON_PLANE {
            return Err(ui_msg!("The survey outline must lie in the plane of the Part face.").into());
        }
        points.push(point);
    }
    Ok(Cut::Sketch { frame, points, closed: true, depth: area.depth })
}
