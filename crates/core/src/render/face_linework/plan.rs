//! Visible face linework in the floor plan and the reflected ceiling plan.

use std::collections::BTreeSet;

use crate::face::FaceId;
use crate::face_linework::FaceLinework;
use crate::geom::{self, P2};
use crate::graphics::Look;
use crate::model::{Element, Guid, Id, Model};
use crate::render::Drawing;
use crate::render::survey::plan::{Bounds, Projection, Surface, overlaps, own_roof};
use crate::view_range::PlanRange;
use crate::view3d::P3;

use super::{Geometry, bounds, geometry, paint};

struct Mark<'a> {
    id: Id,
    item: &'a FaceLinework,
    roof: bool,
    geometry: Geometry,
    bounds: Bounds,
}

#[allow(clippy::too_many_arguments)]
pub(in crate::render) fn draw_plan(
    d: &mut Drawing,
    m: &Model,
    key: Guid,
    look: &Look,
    range: PlanRange,
    up: bool,
    scale: f64,
    underlay: &mut BTreeSet<Id>,
) {
    let lookup = m.lookup();
    let projection = Projection {
        level: m.plan_level(key).map_or(key, |id| m.guid(id)),
        range,
        crop: m.shown_crop(key).filter(|_| !up),
        look,
        detail: d.detail,
        up,
    };
    let face = if up { FaceId::Bottom } else { FaceId::Top };
    let marks: Vec<_> = lookup
        .rare("facelinework")
        .filter(|&id| look.shows(id))
        .filter_map(|id| {
            let Element::FaceLinework(item) = m.elements.get(id)? else { return None };
            if item.face != face {
                return None;
            }
            let host = m.elements.id(item.host).filter(|&id| look.shows(id))?;
            let host = m.elements.get(host).filter(|e| projection.projects(m, e))?;
            let roof = own_roof(host, projection.level);
            let geometry = geometry(m, item, scale);
            let mut points =
                geometry.strokes.iter().flatten().chain(geometry.hatch.iter().flatten()).chain(geometry.fill.iter().flatten()).peekable();
            points.peek()?;
            let bounds = bounds(points.copied().map(xy));
            projection.crop.is_none_or(|crop| overlaps(crop, bounds)).then_some(Mark { id, item, roof, geometry, bounds })
        })
        .collect();
    if marks.is_empty() {
        return;
    }

    let Some(covers) = projection.covers(m, |b| marks.iter().any(|mark| overlaps(b, mark.bounds)), &|| false) else { return };
    let cover_edges: Vec<_> = covers
        .iter()
        .map(|(cover, _)| {
            let ccw = geom::area(&cover.ring) > 0.0;
            geom::ring_edges(&cover.ring).map(|(a, b)| if ccw { (a, b) } else { (b, a) }).collect::<Vec<_>>()
        })
        .collect();
    for Mark { id, item, roof, geometry, .. } in marks {
        let mut top = f64::NEG_INFINITY;
        let mut segment = |seg| {
            let visible = visible_segments(seg, roof, &projection, &covers, &cover_edges);
            for p in visible.iter().flatten() {
                top = top.max(p[2]);
            }
            visible.into_iter().map(|seg| seg.map(xy))
        };
        let mut strokes: Vec<Vec<P2>> = Vec::new();
        for path in geometry.strokes {
            let first = strokes.len();
            for [a, b] in path.windows(2).flat_map(|p| segment([p[0], p[1]])) {
                if strokes.len() > first
                    && let Some(last) = strokes.last_mut().filter(|p| p.last().is_some_and(|p| p.dist(a) < 1e-6))
                {
                    last.push(b);
                } else {
                    strokes.push(vec![a, b]);
                }
            }
        }
        let hatch: Vec<_> = geometry.hatch.into_iter().flat_map(segment).collect();
        let mut fill = Vec::new();
        for triangle in geometry.fill {
            let Some(surface) = Surface::from_triangle(triangle, projection.heights(roof), projection.crop) else { continue };
            let plane = surface.plane;
            let Some(pieces) = projection.visible_fill(surface, roof, &covers, &|| false) else { continue };
            for ring in pieces {
                top = ring.iter().map(|&p| plane.at(p)).fold(top, f64::max);
                fill.push(ring);
            }
        }
        paint(d, m, id, item, &strokes, &hatch, &fill);
        if !up && !roof && range.under(top) {
            underlay.insert(id);
        }
    }
}

fn xy(p: P3) -> P2 {
    P2(p[0], p[1])
}

/// Intersect the interval with the positive side of a linear constraint.
fn positive(span: (f64, f64), a: f64, b: f64) -> Option<(f64, f64)> {
    let (lo, hi) = span;
    match (a >= 0.0, b >= 0.0) {
        (true, true) => Some(span),
        (false, false) => None,
        (true, false) => {
            let hi = hi.min(a / (a - b));
            (lo < hi).then_some((lo, hi))
        }
        (false, true) => {
            let lo = lo.max(a / (a - b));
            (lo < hi).then_some((lo, hi))
        }
    }
}

fn visible_segments(
    [a, b]: [P3; 2],
    roof: bool,
    projection: &Projection<'_>,
    covers: &[(Surface, bool)],
    cover_edges: &[Vec<(P2, P2)>],
) -> Vec<[P3; 2]> {
    let (p, q) = (xy(a), xy(b));
    if p.dist(q) < 1e-9 {
        return Vec::new();
    }
    let heights = projection.heights(roof);
    let clip = |span| {
        let mut span = positive(span, a[2] - heights.start(), b[2] - heights.start())?;
        if heights.end().is_finite() {
            span = positive(span, heights.end() - a[2], heights.end() - b[2])?;
        }
        if let Some([lo, hi]) = projection.crop {
            span = positive(span, p.0 - lo.0, q.0 - lo.0)?;
            span = positive(span, hi.0 - p.0, hi.0 - q.0)?;
            span = positive(span, p.1 - lo.1, q.1 - lo.1)?;
            span = positive(span, hi.1 - p.1, hi.1 - q.1)?;
        }
        Some(span)
    };
    let Some((mut from, to)) = clip((0.0, 1.0)) else { return Vec::new() };
    let extent = bounds([p, q].into_iter());
    let mut hidden: Vec<_> = covers
        .iter()
        .zip(cover_edges)
        .filter(|((cover, _), _)| overlaps(extent, cover.bounds))
        .filter_map(|((cover, over_roof), edges)| {
            let mut span = crate::survey_area::inside(p, q, edges, 1e-6)?;
            let (z0, z1) = (cover.plane.at(p), cover.plane.at(q));
            span = positive(span, projection.nearer(a[2], z0), projection.nearer(b[2], z1))?;
            if *over_roof && !roof {
                span = positive(span, projection.range.cut - z0, projection.range.cut - z1)?;
            }
            Some(span)
        })
        .collect();
    hidden.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let at = |t| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
    let mut shown = Vec::new();
    for (lo, hi) in hidden {
        if lo >= to {
            break;
        }
        if from < lo {
            shown.push([at(from), at(lo)]);
        }
        from = from.max(hi);
    }
    if from < to {
        shown.push([at(from), at(to)]);
    }
    shown
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::engine::Session;
    use crate::geom::P2;
    use crate::model::Id;
    use crate::render::{Drawing, View, draw, draw_ceiling, png};

    const LEVEL: Id = 100000;
    const VIEW: View = View { scale: 0.2, cx: 3000.0, cy: 2000.0, width: 1200, height: 800, angle: 0.0 };
    const INK: (u8, u8, u8) = (210, 18, 123);

    fn setup() -> Session {
        let mut s = Session::new();
        s.execute("line_style", &json!({"name": "Field tracing", "color": [INK.0, INK.1, INK.2], "pen": 8})).unwrap();
        s
    }

    fn create(s: &mut Session, command: &str, p: Value) -> Id {
        s.execute(command, &p).unwrap()["id"].as_u64().unwrap()
    }

    fn pixel(d: &Drawing, p: P2) -> (u8, u8, u8) {
        let (x, y) = d.view.px(p);
        let pixmap = tiny_skia::Pixmap::decode_png(&png(d).unwrap()).unwrap();
        let p = pixmap.pixel(x as u32, y as u32).unwrap();
        (p.red(), p.green(), p.blue())
    }

    #[test]
    fn floor_plan_paints_and_picks_top_linework_where_its_host_is_visible() {
        let mut s = setup();
        let floor = create(&mut s, "floor", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]]}));
        let cover = create(
            &mut s,
            "floor",
            json!({
                "boundary": [[2300, 300], [3200, 300], [3200, 3500], [2300, 3500]], "offset": 300,
            }),
        );
        let solid = s.model.fill_patterns.iter().find(|(_, p)| p.is_solid()).unwrap().0.clone();
        let area = create(
            &mut s,
            "face_linework",
            json!({
                "host": floor, "face": "top", "style": "Field tracing", "fill": solid, "detail": "fine",
                "curves": [{"points": [[1000, 600], [4300, 600], [4300, 3100], [1000, 3100]], "closed": true}],
            }),
        );
        create(
            &mut s,
            "face_linework",
            json!({
                "host": floor, "face": "bottom", "style": "Field tracing",
                "curves": [{"start": [1000, 3500], "end": [4300, 3500]}],
            }),
        );

        let visible = P2(1470.0, 2000.0);
        let covered = P2(2700.0, 2000.0);
        let plan = draw(&s.model, LEVEL, VIEW);
        assert_eq!(pixel(&plan, visible), INK);
        assert_eq!(plan.pick(VIEW.px(visible), 2.0), Some(area));
        assert_ne!(pixel(&plan, covered), INK);
        assert_ne!(plan.pick(VIEW.px(covered), 2.0), Some(area));
        assert_ne!(pixel(&plan, P2(1500.0, 3500.0)), INK);

        s.execute("graphics", &json!({"view": LEVEL, "hide_elements": [cover]})).unwrap();
        assert_eq!(pixel(&draw(&s.model, LEVEL, VIEW), covered), INK);
        s.execute("crop", &json!({"view": LEVEL, "region": [[0, 0], [2200, 4000]]})).unwrap();
        assert_ne!(pixel(&draw(&s.model, LEVEL, VIEW), covered), INK);
        s.execute("detail", &json!({"view": LEVEL, "detail": "medium"})).unwrap();
        assert_ne!(pixel(&draw(&s.model, LEVEL, VIEW), visible), INK);
        s.execute("detail", &json!({"view": LEVEL, "detail": "fine"})).unwrap();
        s.execute("graphics", &json!({"view": LEVEL, "hide_elements": [floor]})).unwrap();
        assert_ne!(pixel(&draw(&s.model, LEVEL, VIEW), visible), INK);
        s.execute("graphics", &json!({"view": LEVEL, "show_elements": [floor]})).unwrap();
        assert_eq!(pixel(&draw(&s.model, LEVEL, VIEW), visible), INK);
        s.execute("modify", &json!({"id": LEVEL, "view_range": {"bottom": 100, "depth": 100}})).unwrap();
        assert_ne!(pixel(&draw(&s.model, LEVEL, VIEW), visible), INK);
    }

    #[test]
    fn reflected_plan_picks_a_ceiling_stroke_where_a_lower_ceiling_leaves_it_visible() {
        let mut s = setup();
        let ceiling = create(&mut s, "ceiling", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "offset": 2800}));
        let cover = create(
            &mut s,
            "ceiling",
            json!({
                "boundary": [[2300, 300], [3200, 300], [3200, 3500], [2300, 3500]], "offset": 2500,
            }),
        );
        let stroke = create(
            &mut s,
            "face_linework",
            json!({
                "host": ceiling, "face": "bottom", "style": "Field tracing",
                "curves": [{"start": [1000, 2000], "end": [4300, 2000]}],
            }),
        );
        create(
            &mut s,
            "face_linework",
            json!({
                "host": ceiling, "face": "top", "style": "Field tracing",
                "curves": [{"start": [1000, 3300], "end": [4300, 3300]}],
            }),
        );

        let visible = P2(1500.0, 2000.0);
        let covered = P2(2700.0, 2000.0);
        let plan = draw_ceiling(&s.model, LEVEL, VIEW);
        assert_eq!(pixel(&plan, visible), INK);
        assert_eq!(plan.pick(VIEW.px(visible), 2.0), Some(stroke));
        assert_ne!(pixel(&plan, covered), INK);
        assert_ne!(plan.pick(VIEW.px(covered), 2.0), Some(stroke));
        assert_ne!(pixel(&plan, P2(1500.0, 3300.0)), INK);

        s.execute("graphics", &json!({"view": LEVEL, "hide_elements": [cover]})).unwrap();
        assert_eq!(pixel(&draw_ceiling(&s.model, LEVEL, VIEW), covered), INK);
        s.execute("graphics", &json!({"view": LEVEL, "hide_elements": [ceiling]})).unwrap();
        assert_ne!(pixel(&draw_ceiling(&s.model, LEVEL, VIEW), visible), INK);
    }
}
