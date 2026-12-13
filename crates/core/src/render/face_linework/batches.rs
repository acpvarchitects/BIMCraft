//! Share the samples and decal of unchanged interior polylines between model snapshots.

use std::collections::{BTreeMap, VecDeque};
use std::mem::size_of;
use std::sync::{Arc, Mutex};

use super::{PatchClip, TriangleBudget, lift_path, lift_triangles, step};
use crate::curves::Curve;
use crate::face::{Chart, Surface};
use crate::face_linework::{FaceLinework, FaceRect};
use crate::geom::P2;
use crate::model::Guid;
use crate::view3d::{P3, render_pool};

const BATCH_SIZE: usize = 128;
const MAX_DRAWINGS: usize = 8;
const MAX_BYTES: usize = 48 << 20;
// Reject pathological batches before spawning unbounded work. They use the normal renderer.
const BATCH_POINTS: usize = 4_096;
const BATCH_TRIANGLES: usize = 8_192;

#[derive(Clone, Default)]
pub(crate) struct Cache(Arc<Mutex<Stored>>);

#[derive(Default)]
struct Stored {
    drawings: BTreeMap<Guid, Arc<DrawingBatches>>,
    recent: VecDeque<Guid>,
    bytes: usize,
}

pub(super) struct DrawingBatches {
    chart: Chart,
    station_scale: f64,
    pub(super) batches: Vec<Batch>,
    bytes: usize,
}

#[derive(Clone)]
pub(super) struct Batch {
    strokes: Arc<Strokes>,
    pub(super) ink: Option<Ink>,
}

struct Strokes {
    curves: Box<[Curve]>,
    clipped: Vec<Vec<P2>>,
    lifted: Vec<Arc<[P3]>>,
    bytes: usize,
}

#[derive(Clone)]
pub(super) struct Ink {
    width: f64,
    pub(super) tris: Arc<[[P3; 3]]>,
}

impl Cache {
    pub(super) fn get(
        &self,
        drawing: Guid,
        a: &FaceLinework,
        chart: &Chart,
        station_scale: f64,
        width: Option<f64>,
    ) -> Option<Arc<DrawingBatches>> {
        // Batches are independent only when the chart has no seam and no holes. Filled
        // drawings still need the whole stroke set to solve their boundary.
        if a.fill.is_some() || a.curves.len() < BATCH_SIZE || !(chart.is_single_plane() || matches!(chart.surface, Surface::Side { .. })) {
            return None;
        }
        let rect = FaceRect::new(chart)?;
        let before = self.0.lock().ok()?.drawings.get(&drawing).cloned().filter(|d| d.chart == *chart && d.station_scale == station_scale);
        let chunks: Vec<_> = a.curves.chunks(BATCH_SIZE).enumerate().collect();
        let reuse = |(index, curves): (usize, &[Curve])| {
            before.as_ref().and_then(|d| d.batches.get(index)).filter(|b| b.strokes.curves.as_ref() == curves)
        };
        let current =
            |chunk: (usize, &[Curve])| reuse(chunk).filter(|b| width.is_none_or(|w| b.ink.as_ref().is_some_and(|ink| ink.width == w)));
        let misses = chunks.iter().filter(|&&chunk| current(chunk).is_none()).count();
        if misses == 0
            && let Some(before) = &before
            && before.batches.len() == chunks.len()
        {
            self.0.lock().ok()?.touch(drawing);
            return Some(Arc::clone(before));
        }
        let clip = width.map(|_| PatchClip::new(chart));
        let make = |chunk @ (_, curves): (usize, &[Curve])| {
            if let Some(batch) = current(chunk) {
                return Some(batch.clone());
            }
            let strokes = match reuse(chunk) {
                Some(batch) => Arc::clone(&batch.strokes),
                None => Arc::new(Strokes::new(curves, chart, rect, station_scale)?),
            };
            let ink = match width.zip(clip.as_ref()) {
                Some((width, clip)) => Some(Ink::new(&strokes, chart, clip, width)?),
                None => None,
            };
            Some(Batch { strokes, ink })
        };
        let batches: Vec<Batch> = if let Some(pool) = (misses >= 4).then(render_pool).flatten() {
            use rayon::prelude::*;
            pool.install(|| chunks.into_par_iter().map(make).collect::<Option<Vec<_>>>())?
        } else {
            chunks.into_iter().map(make).collect::<Option<Vec<_>>>()?
        };
        let bytes = size_of::<DrawingBatches>()
            + batches.iter().map(|b| size_of::<Batch>() + b.strokes.bytes + b.ink.as_ref().map_or(0, Ink::bytes)).sum::<usize>();
        let entry = Arc::new(DrawingBatches { chart: chart.clone(), station_scale, batches, bytes });
        if bytes <= MAX_BYTES {
            self.0.lock().ok()?.insert(drawing, Arc::clone(&entry));
        }
        Some(entry)
    }
}

impl Stored {
    fn touch(&mut self, drawing: Guid) {
        self.recent.retain(|&id| id != drawing);
        self.recent.push_back(drawing);
    }

    fn insert(&mut self, drawing: Guid, entry: Arc<DrawingBatches>) {
        self.bytes += entry.bytes;
        if let Some(old) = self.drawings.insert(drawing, entry) {
            self.bytes -= old.bytes;
        }
        self.touch(drawing);
        while self.drawings.len() > MAX_DRAWINGS || self.bytes > MAX_BYTES {
            let Some(id) = self.recent.pop_front() else { break };
            if let Some(old) = self.drawings.remove(&id) {
                self.bytes -= old.bytes;
            }
        }
    }
}

impl Batch {
    pub(super) fn lifted(&self) -> impl Iterator<Item = &Arc<[P3]>> {
        self.strokes.lifted.iter()
    }
}

impl Strokes {
    fn new(curves: &[Curve], chart: &Chart, rect: FaceRect, k: f64) -> Option<Self> {
        let mut clipped = Vec::with_capacity(curves.len());
        let mut lifted = Vec::with_capacity(curves.len());
        let mut drawn = 0;
        let mut raw = 0;
        let step = step(chart);
        for curve in curves {
            let Curve::Poly { points, arcs, closed } = curve else { return None };
            if !arcs.is_empty() || points.len() < 2 || raw + points.len() + usize::from(*closed) > BATCH_POINTS {
                return None;
            }
            let mut path: Vec<_> = points.iter().map(|p| P2(p.0 * k, p.1)).collect();
            if *closed {
                path.push(path[0]);
            }
            if !rect.contains(&path) || path.windows(2).any(|p| p[0].dist(p[1]) <= crate::face_linework::EPS) {
                return None;
            }
            let line = lift_path(chart, &path, step, BATCH_POINTS + 1 - drawn);
            drawn += line.len();
            if drawn > BATCH_POINTS {
                return None;
            }
            raw += path.len();
            clipped.push(path);
            lifted.push(Arc::from(line));
        }
        let bytes = size_of::<Self>()
            + curves.len() * (size_of::<Curve>() + size_of::<Vec<P2>>() + size_of::<Arc<[P3]>>() + 2 * size_of::<usize>())
            + clipped.iter().map(|path| path.capacity() * size_of::<P2>()).sum::<usize>()
            + raw * size_of::<P2>()
            + drawn * size_of::<P3>();
        Some(Self { curves: curves.into(), clipped, lifted, bytes })
    }
}

impl Ink {
    fn new(strokes: &Strokes, chart: &Chart, clip: &PatchClip<'_>, width: f64) -> Option<Self> {
        let mut uv = TriangleBudget::new(BATCH_TRIANGLES);
        for path in &strokes.clipped {
            // A wide pen can cross the boundary even when its centreline is inside.
            // Trim its mitres with the same patch clipper as the uncached drawing.
            let ribbon = super::decal::ribbon(path, width);
            let patch = clip.triangles_with_limit(ribbon.into_iter(), BATCH_TRIANGLES - uv.triangles.len());
            if patch.incomplete || !uv.append(patch) {
                return None;
            }
        }
        let tris = lift_triangles(chart, uv.triangles, super::decal::OFFSET + 0.1);
        Some(Self { width, tris: Arc::from(tris) })
    }

    fn bytes(&self) -> usize {
        self.tris.len() * size_of::<[P3; 3]>() + 2 * size_of::<usize>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Session;
    use crate::graphics::Look;
    use crate::model::{Element, Id, Model};
    use crate::view3d::{Scene, gpu::Mesh};
    use serde_json::json;

    fn entry(m: &Model, id: Id, width: f64) -> Arc<DrawingBatches> {
        let Some(Element::FaceLinework(a)) = m.elements.get(id) else { panic!("missing face linework") };
        let chart = m.face_chart(a.host, a.face).unwrap();
        let k = chart.station_scale();
        m.derived.face_linework_batches.get(m.guid(id), a, &chart.developed(), k, Some(width)).unwrap()
    }

    fn assert_render_parity(m: &Model, id: Id, expect_cached: bool) -> Vec<[P3; 3]> {
        let Some(Element::FaceLinework(a)) = m.elements.get(id) else { panic!("missing face linework") };
        let oracle = super::super::decal(m, a).unwrap();
        assert!(!oracle.1.is_empty() && !oracle.2);
        let cached = super::super::stroke_decals(m, m.guid(id), a);
        assert_eq!(cached.is_some(), expect_cached, "unexpected decal cache eligibility");
        if let Some(cached) = cached {
            assert_eq!(cached, oracle);
        } else {
            // Scene must retain the uncached decal when the chart loses eligibility.
            let mesh = Mesh::new(&Scene::new(m), &Look::of_3d(m)).unwrap();
            let actual = mesh.vertices[mesh.ink_from..mesh.clear_from]
                .iter()
                .filter(|v| v.owner != 0 && mesh.owners[v.owner as usize - 1].id == id)
                .map(|v| v.position);
            let expected = oracle.1.iter().flatten().map(|p| -> [f32; 3] { std::array::from_fn(|i| (p[i] - mesh.origin[i]) as f32) });
            assert!(actual.eq(expected), "fallback mesh differs from the uncached decal");
        }
        let (_, actual) = super::super::surface_geometry(m, id, a, 100.0).unwrap();
        assert_eq!(actual.strokes, super::super::geometry(m, a, 100.0).strokes);
        oracle.1
    }

    #[test]
    fn developed_wall_accepts_only_straight_level_edges_in_station_order() {
        let mut s = Session::new();
        let host =
            s.execute("wall", &json!({"points": [[0, 0], [4000, 0]], "height": 3000, "arc": 30})).unwrap()["ids"][0].as_u64().unwrap();
        let mut chart = s.model.face_chart(s.model.guid(host), crate::face::FaceId::Exterior).unwrap().developed();
        assert!(chart.outline[0].len() > 4);
        assert!(FaceRect::new(&chart).is_some());
        chart.outline[0][1].1 += 0.001;
        assert!(FaceRect::new(&chart).is_none());
        chart.outline[0][1].1 = chart.outline[0][0].1;
        chart.outline[0].swap(1, 2);
        assert!(FaceRect::new(&chart).is_none());
    }

    #[test]
    fn edits_style_and_undo_reuse_unchanged_stroke_batches() {
        let mut s = Session::new();
        let host =
            s.execute("wall", &json!({"points": [[0, 0], [4000, 0]], "height": 3000, "arc": 30})).unwrap()["ids"][0].as_u64().unwrap();
        // Five cold batches exercise the parallel path when the render pool is available.
        let mut curves: Vec<_> = (0..=4 * BATCH_SIZE)
            .map(|i| {
                // A stroke closer than half a pen width to the border exercises clipped ink.
                let x = if i == 0 { 3 } else { 30 + 15 * (i % 200) };
                let y = 100 + 50 * (i / 200);
                json!({"points": [[x, y], [x + 10, y], [x + 10, y + 10], [x, y + 10]], "closed": true})
            })
            .collect();
        let command = json!({"host": host, "face": "exterior", "style": "Thin Lines", "curves": curves});
        let id = s.execute("face_linework", &command).unwrap()["id"].as_u64().unwrap();
        let initial = entry(&s.model, id, 10.0);
        assert_eq!(initial.batches.len(), 5);
        let original = assert_render_parity(&s.model, id, true);

        curves[1]["points"][0] = json!([44, 100]);
        s.execute("face_linework", &json!({"id": id, "curves": curves})).unwrap();
        let edited = entry(&s.model, id, 10.0);
        assert!(!Arc::ptr_eq(&initial.batches[0].strokes, &edited.batches[0].strokes));
        for (old, new) in initial.batches.iter().zip(&edited.batches).skip(1) {
            assert!(Arc::ptr_eq(&old.strokes, &new.strokes));
            assert!(Arc::ptr_eq(&old.ink.as_ref().unwrap().tris, &new.ink.as_ref().unwrap().tris));
        }
        assert_ne!(assert_render_parity(&s.model, id, true), original);

        s.execute("line_style", &json!({"name": "Thin Lines", "color": [120, 22, 30]})).unwrap();
        let colored = entry(&s.model, id, 10.0);
        assert!(Arc::ptr_eq(&edited, &colored));
        let recolored = assert_render_parity(&s.model, id, true);
        s.execute("line_style", &json!({"name": "Thin Lines", "pen": 8})).unwrap();
        let scale = s.model.units.default_scale();
        let pen = s.model.line_styles["Thin Lines"].pen;
        let width = s.model.line_weights().at(scale).mm(pen, false).max(0.1) * scale;
        let wider = entry(&s.model, id, width);
        for (old, new) in colored.batches.iter().zip(&wider.batches) {
            assert!(Arc::ptr_eq(&old.strokes, &new.strokes));
            assert!(!Arc::ptr_eq(&old.ink.as_ref().unwrap().tris, &new.ink.as_ref().unwrap().tris));
        }
        assert_ne!(assert_render_parity(&s.model, id, true), recolored);

        s.execute("undo", &json!({})).unwrap();
        s.execute("undo", &json!({})).unwrap();
        s.execute("undo", &json!({})).unwrap();
        let undone = entry(&s.model, id, 10.0);
        assert_eq!(initial.batches[0].ink.as_ref().unwrap().tris, undone.batches[0].ink.as_ref().unwrap().tris);
        assert!(Arc::ptr_eq(&initial.batches[1].strokes, &undone.batches[1].strokes));
        assert_eq!(assert_render_parity(&s.model, id, true), original);
    }

    #[test]
    fn warm_batches_follow_host_moves_and_fall_back_for_openings() {
        for arc in [0, 30] {
            let mut s = Session::new();
            let host =
                s.execute("wall", &json!({"points": [[0, 0], [4000, 0]], "height": 3000, "arc": arc})).unwrap()["ids"][0].as_u64().unwrap();
            s.execute("type", &json!({"category": "window", "name": "Batch opening", "width": 1000, "height": 1000, "sill": 600})).unwrap();
            let curves: Vec<_> = (0..=2 * BATCH_SIZE)
                .map(|i| {
                    let x = 200 + 10 * i;
                    let y = 500 + 100 * (i % 7);
                    json!({"points": [[x, y], [x + 8, y], [x + 8, y + 8]]})
                })
                .collect();
            let drawing = json!({"host": host, "face": "exterior", "style": "Thin Lines", "curves": curves});
            let id = s.execute("face_linework", &drawing).unwrap()["id"].as_u64().unwrap();
            let original = assert_render_parity(&s.model, id, true);
            let before = entry(&s.model, id, 10.0);

            s.execute("move", &json!({"ids": [host], "by": [500, 300]})).unwrap();
            let moved = assert_render_parity(&s.model, id, true);
            let after = entry(&s.model, id, 10.0);
            assert_ne!(moved, original);
            assert!(before.batches.iter().zip(&after.batches).all(|(old, new)| !Arc::ptr_eq(&old.strokes, &new.strokes)));

            s.execute("window", &json!({"wall": host, "offset": 1500, "type": "Batch opening"})).unwrap();
            assert_ne!(assert_render_parity(&s.model, id, false), moved);

            s.execute("undo", &json!({})).unwrap();
            assert_eq!(assert_render_parity(&s.model, id, true), moved);
            assert!(Arc::ptr_eq(&after, &entry(&s.model, id, 10.0)));
            s.execute("undo", &json!({})).unwrap();
            assert_eq!(assert_render_parity(&s.model, id, true), original);
        }
    }
}
