//! Visible face linework in the floor plan and the reflected ceiling plan.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use crate::face::FaceId;
use crate::family::Family;
use crate::fills::FillPattern;
use crate::geom::{self, P2};
use crate::graphics::Look;
use crate::model::{Element, Guid, Id, Material, Model, Types};
use crate::render::survey::plan::{Bounds, Projection, Surface, overlaps, own_roof};
use crate::render::{Crop, Drawing, detail_of, plan_range_of};
use crate::shared::Identity;
use crate::view_range::PlanRange;
use crate::view3d::P3;

use super::{Geometry, bounds, paint, surface_geometry};

struct Mark {
    id: Id,
    roof: bool,
    geometry: Geometry,
    bounds: Bounds,
}

/// Keeps projected model-space curves across zoom, pan and raster or vector output.
#[derive(Default)]
pub(crate) struct Cache(Mutex<Option<Entry>>);

struct Entry {
    elements: (u64, u64),
    types: Identity<Types>,
    families: Identity<BTreeMap<String, Family>>,
    materials: Identity<BTreeMap<String, Material>>,
    views: BTreeMap<(Guid, bool, u64), CachedView>,
}

impl Entry {
    fn new(m: &Model) -> Self {
        Self {
            elements: m.elements.state(),
            types: m.types.identity(),
            families: m.families.identity(),
            materials: m.materials.identity(),
            views: BTreeMap::new(),
        }
    }

    fn matches(&self, m: &Model) -> bool {
        self.elements == m.elements.state()
            && self.types.is_of(&m.types)
            && self.families.is_of(&m.families)
            && self.materials.is_of(&m.materials)
    }
}

struct CachedView {
    look: Arc<Look>,
    range: PlanRange,
    crop: Option<Crop>,
    fills: UsedFills,
    visible: Arc<Visible>,
}

impl Cache {
    pub(crate) fn clear(&self) {
        if let Ok(mut entry) = self.0.lock() {
            *entry = None;
        }
    }

    pub(in crate::render) fn get(
        &self,
        m: &Model,
        key: Guid,
        up: bool,
        scale: f64,
        look: Arc<Look>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Option<Arc<Visible>> {
        if cancelled() {
            return None;
        }
        let level = m.plan_level(key).map_or(key, |id| m.guid(id));
        let range = plan_range_of(m, key, level, up);
        let crop = Crop::of(m, key).filter(|_| !up);
        let view = (key, up, scale.to_bits());
        if let Ok(cache) = self.0.lock()
            && let Some(entry) = cache.as_ref().filter(|e| e.matches(m))
            && let Some(cached) = entry.views.get(&view)
            && cached.look == look
            && cached.range == range
            && cached.crop == crop
            && cached.fills.iter().all(|(name, p)| m.fill_patterns.get(name) == p.as_ref())
        {
            return Some(Arc::clone(&cached.visible));
        }
        let projection = Projection { level, range, crop, look: &look, detail: detail_of(m, key), up };
        let (visible, fills) = make(m, &projection, scale, cancelled)?;
        let visible = Arc::new(visible);
        if cancelled() {
            return None;
        }
        if let Ok(mut cache) = self.0.lock() {
            if cache.as_ref().is_none_or(|entry| !entry.matches(m)) {
                *cache = Some(Entry::new(m));
            }
            if let Some(entry) = cache.as_mut() {
                if entry.views.len() == 4 && !entry.views.contains_key(&view) {
                    entry.views.pop_first();
                }
                entry.views.insert(view, CachedView { look, range, crop, fills, visible: Arc::clone(&visible) });
            }
        }
        Some(visible)
    }
}

#[derive(Default)]
pub(in crate::render) struct Visible {
    marks: Vec<VisibleMark>,
}

struct VisibleMark {
    id: Id,
    strokes: Vec<Vec<P2>>,
    hatch: Vec<[P2; 2]>,
    fill: Vec<Vec<P2>>,
    faded: bool,
}

impl Visible {
    pub(in crate::render) fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }

    pub(in crate::render) fn paint(&self, d: &mut Drawing, m: &Model, underlay: &mut BTreeSet<Id>) {
        for mark in &self.marks {
            let Some(Element::FaceLinework(item)) = m.elements.get(mark.id) else { continue };
            paint(d, m, mark.id, item, &mark.strokes, &mark.hatch, &mark.fill);
            if mark.faded {
                underlay.insert(mark.id);
            }
        }
    }
}

type UsedFills = BTreeMap<String, Option<FillPattern>>;

fn make(m: &Model, projection: &Projection<'_>, scale: f64, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<(Visible, UsedFills)> {
    let face = if projection.up { FaceId::Bottom } else { FaceId::Top };
    let lookup = m.lookup();
    let mut marks = Vec::new();
    let mut fills = UsedFills::new();
    for id in lookup.rare("facelinework").filter(|&id| projection.look.shows(id)) {
        if cancelled() {
            return None;
        }
        let Some(Element::FaceLinework(item)) = m.elements.get(id) else { continue };
        if item.face != face {
            continue;
        }
        let Some(host) = m.elements.id(item.host).filter(|&id| projection.look.shows(id)).and_then(|id| m.elements.get(id)) else {
            continue;
        };
        if !projection.projects(m, host) {
            continue;
        }
        let roof = !projection.up && own_roof(host, projection.level);
        if let Some(fill) = &item.fill {
            fills.entry(fill.clone()).or_insert_with(|| m.fill_patterns.get(fill).cloned());
        }
        let Some((_, geometry)) = surface_geometry(m, id, item, scale) else { continue };
        if cancelled() {
            return None;
        }
        let mut points = geometry
            .strokes
            .iter()
            .flat_map(|path| path.iter())
            .chain(geometry.hatch.iter().flatten())
            .chain(geometry.fill.iter().flatten())
            .peekable();
        if points.peek().is_none() {
            continue;
        }
        let bounds = bounds(points.copied().map(xy));
        if projection.crop.is_none_or(|crop| overlaps(super::super::survey::plan::bounds(&crop.corners()), bounds)) {
            marks.push(Mark { id, roof, geometry, bounds });
        }
    }
    if marks.is_empty() {
        return Some((Visible::default(), fills));
    }

    let covers = projection.covers(m, |b| marks.iter().any(|mark| overlaps(b, mark.bounds)), cancelled)?;
    let cover_edges: Vec<_> = covers
        .iter()
        .map(|(cover, _)| {
            if cancelled() {
                return None;
            }
            let ccw = geom::area(&cover.ring) > 0.0;
            Some(geom::ring_edges(&cover.ring).map(|(a, b)| if ccw { (a, b) } else { (b, a) }).collect::<Vec<_>>())
        })
        .collect::<Option<_>>()?;
    let mut visible = Visible::default();
    for Mark { id, roof, geometry, .. } in marks {
        if cancelled() {
            return None;
        }
        let mut top = f64::NEG_INFINITY;
        let mut segment = |seg| {
            let visible = visible_segments(seg, roof, projection, &covers, &cover_edges, cancelled)?;
            for p in visible.iter().flatten() {
                top = top.max(p[2]);
            }
            Some(visible.into_iter().map(|seg| seg.map(xy)))
        };
        let mut strokes: Vec<Vec<P2>> = Vec::new();
        for path in geometry.strokes {
            let first = strokes.len();
            for p in path.windows(2) {
                for [a, b] in segment([p[0], p[1]])? {
                    if strokes.len() > first
                        && let Some(last) = strokes.last_mut().filter(|p| p.last().is_some_and(|p| p.dist(a) < 1e-6))
                    {
                        last.push(b);
                    } else {
                        strokes.push(vec![a, b]);
                    }
                }
            }
        }
        let mut hatch = Vec::new();
        for p in geometry.hatch {
            hatch.extend(segment(p)?);
        }
        let mut fill = Vec::new();
        for triangle in geometry.fill {
            if cancelled() {
                return None;
            }
            let Some(surface) = Surface::from_triangle(triangle, projection.heights(roof), projection.crop) else { continue };
            let plane = surface.plane;
            let pieces = projection.visible_fill(surface, roof, &covers, cancelled)?;
            for ring in pieces {
                top = ring.iter().map(|&p| plane.at(p)).fold(top, f64::max);
                fill.push(ring);
            }
        }
        if !(strokes.is_empty() && hatch.is_empty() && fill.is_empty()) {
            let faded = !projection.up && !roof && projection.range.under(top);
            visible.marks.push(VisibleMark { id, strokes, hatch, fill, faded });
        }
    }
    Some((visible, fills))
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
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<[P3; 2]>> {
    if cancelled() {
        return None;
    }
    let (p, q) = (xy(a), xy(b));
    if p.dist(q) < 1e-9 {
        return Some(Vec::new());
    }
    let heights = projection.heights(roof);
    let clip = |span| {
        let mut span = positive(span, a[2] - heights.start(), b[2] - heights.start())?;
        if heights.end().is_finite() {
            span = positive(span, heights.end() - a[2], heights.end() - b[2])?;
        }
        if let Some(crop) = projection.crop {
            let (p, q) = (crop.framed(p), crop.framed(q));
            span = positive(span, p.0 - crop.lo.0, q.0 - crop.lo.0)?;
            span = positive(span, crop.hi.0 - p.0, crop.hi.0 - q.0)?;
            span = positive(span, p.1 - crop.lo.1, q.1 - crop.lo.1)?;
            span = positive(span, crop.hi.1 - p.1, crop.hi.1 - q.1)?;
        }
        Some(span)
    };
    let Some((mut from, to)) = clip((0.0, 1.0)) else { return Some(Vec::new()) };
    let extent = bounds([p, q].into_iter());
    let mut hidden = Vec::new();
    for ((cover, over_roof), edges) in covers.iter().zip(cover_edges) {
        if cancelled() {
            return None;
        }
        if !overlaps(extent, cover.bounds) {
            continue;
        }
        let Some(span) = crate::survey_area::inside(p, q, edges, 1e-6) else { continue };
        let (z0, z1) = (cover.plane.at(p), cover.plane.at(q));
        let Some(span) = positive(span, projection.nearer(a[2], z0), projection.nearer(b[2], z1)) else { continue };
        let span = if *over_roof && !roof { positive(span, projection.range.cut - z0, projection.range.cut - z1) } else { Some(span) };
        hidden.extend(span);
    }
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
    Some(shown)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use serde_json::{Value, json};

    use super::*;
    use crate::engine::Session;
    use crate::render::{View, draw, draw_cancellable, draw_ceiling, draw_ceiling_cancellable, png};

    const LEVEL: Id = 100000;
    const VIEW: View = View { scale: 0.2, cx: 3000.0, cy: 2000.0, width: 1200, height: 800, angle: 0.0 };
    const INK: (u8, u8, u8) = (210, 18, 123);

    fn setup() -> Session {
        let mut s = Session::new();
        s.execute("line_style", &json!({"name": "Field tracing", "color": [INK.0, INK.1, INK.2], "pen": 8})).unwrap();
        s
    }

    #[test]
    fn reflected_plan_draws_floor_and_roof_soffits_within_its_own_range() {
        let mut s = setup();
        let floor = create(&mut s, "floor", json!({"boundary": [[0, 0], [4300, 0], [4300, 4000], [0, 4000]], "offset": 3000}));
        let stroke = create(
            &mut s,
            "face_linework",
            json!({
                "host": floor, "face": "bottom", "style": "Field tracing",
                "curves": [{"start": [1000, 2000], "end": [4000, 2000]}],
            }),
        );
        let roof = create(
            &mut s,
            "roof",
            json!({"level": LEVEL, "boundary": [[4500, 0], [6000, 0], [6000, 4000], [4500, 4000]], "offset": 2750, "slope": 0}),
        );
        let roof_stroke = create(
            &mut s,
            "face_linework",
            json!({
                "host": roof, "face": "bottom", "style": "Field tracing",
                "curves": [{"start": [4650, 2000], "end": [5750, 2000]}],
            }),
        );
        let point = P2(1500.0, 2000.0);
        let roof_point = P2(5000.0, 2000.0);
        let plan = draw_ceiling_cancellable(&s.model, LEVEL, VIEW, &|| false).unwrap();
        assert_eq!(pixel(&plan, point), INK);
        assert_eq!(plan.pick(VIEW.px(point), 2.0), Some(stroke));
        assert_eq!(pixel(&plan, roof_point), INK);
        assert_eq!(plan.pick(VIEW.px(roof_point), 2.0), Some(roof_stroke));
        s.execute("modify", &json!({"id": LEVEL, "view_range": {"top": 2500}})).unwrap();
        assert_ne!(pixel(&draw_ceiling(&s.model, LEVEL, VIEW), point), INK);
        assert_ne!(pixel(&draw_ceiling(&s.model, LEVEL, VIEW), roof_point), INK);
    }

    #[test]
    fn plans_warm_the_cache_and_cancel_before_publishing_partial_linework() {
        let mut s = setup();
        s.execute("fill_pattern", &json!({"name": "Field hatch", "lines": [{"angle": 0, "spacing": 2}]})).unwrap();
        let floor = create(&mut s, "floor", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]]}));
        let patch = create(
            &mut s,
            "face_linework",
            json!({
                "host": floor, "face": "top", "style": "Field tracing", "fill": "Field hatch",
                "curves": [{"points": [[1000, 600], [4300, 600], [4300, 3100], [1000, 3100]], "closed": true}],
            }),
        );
        let mut model = (*s.model).clone();
        let key = model.guid(LEVEL);
        let scale = crate::graphics::scale_of(&model, key);
        let cache = &model.derived.plan_face_linework;
        let visits = AtomicUsize::new(0);
        let cancelled = || visits.fetch_add(1, Ordering::Relaxed) >= 5;
        assert!(draw_cancellable(&model, LEVEL, VIEW, &cancelled).is_none());
        assert!(cache.0.lock().unwrap().is_none(), "a cancelled draw must leave no partial linework in the cache");

        assert!(draw_cancellable(&model, LEVEL, VIEW, &|| false).unwrap().owners.contains(&Some(patch)));
        let first = Arc::clone(&cache.0.lock().unwrap().as_ref().unwrap().views[&(key, false, scale.to_bits())].visible);
        let cached =
            |m: &Model, scale| m.derived.plan_face_linework.get(m, key, false, scale, Arc::new(Look::of(m, key)), &|| false).unwrap();
        let resized = View { width: 1400, ..VIEW };
        assert!(draw(&model, LEVEL, resized).owners.contains(&Some(patch)));
        assert!(Arc::ptr_eq(&first, &cached(&model, scale)));
        assert_ne!(first.marks[0].hatch, cached(&model, scale * 2.0).marks[0].hatch);

        // A library edit can leave every element revision unchanged.
        model.fill_patterns.get_mut("Field hatch").unwrap().lines[0].angle = 90.0;
        let edited = cached(&model, scale);
        assert_ne!(first.marks[0].hatch, edited.marks[0].hatch);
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
