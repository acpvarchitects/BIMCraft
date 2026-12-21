//! Face photos sample the triangle already visible at a pixel. They follow the
//! model's physical voids and occlusion without adding coplanar geometry.

use super::{Camera, Clip, Look, P3, Scene, Tri, add, cross, dot, edge_at, mul, per_pixel, sub, unit};
use crate::face::{Chart, Surface};
use crate::geom::{self, P2};
use crate::graphics::VisualStyle;
use crate::model::{Element, Id, Model};
use crate::render::face_image::{self, Photo};
use crate::render::{Prim, Rgb, View};
use crate::walls::{self, Axis};

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Whether the renderer needs to sample a linked photo in this view.
pub fn has_face_images(m: &Model, look: &Look) -> bool {
    look.style() != VisualStyle::Wireframe && face_image::visible(m, look).next().is_some()
}

/// Distance tolerance in mm for a tessellated or boolean-cut surface.
const SURFACE_TOL: f64 = 0.02;

struct WallChords {
    regular: Vec<f64>,
    fallback: Vec<f64>,
}

impl WallChords {
    fn new(m: &Model, host: Id, chart: &Chart) -> Option<Self> {
        let Surface::Side { axis, .. } = &chart.surface else { return None };
        axis.arc()?;
        let w = m.wall(host)?;
        if w.imported.is_some() || walls::slant::lofted(m, host, Some(&m.wall_index())) {
            return None;
        }
        let mut regular = Vec::new();
        let mut rectangular = Vec::new();
        for id in m.lookup().referrers(&chart.element) {
            let Some(e @ (Element::Door(o) | Element::Window(o))) = m.elements.get(id) else { continue };
            if o.host != chart.element {
                continue;
            }
            if let Some(h) = walls::hole(m, w, e, o) {
                rectangular.extend([h.s0, h.s1]);
                if m.opening_voids_local(e).is_empty() {
                    regular.extend([h.s0, h.s1]);
                }
            }
        }
        let regular = walls::body_stations(w, regular.into_iter());
        // If a custom cut fails, the mesh builder retries with rectangular
        // openings. Those extra jambs split the same circular side into chords.
        let mut fallback = walls::body_stations(w, rectangular.into_iter());
        if fallback == regular {
            fallback.clear();
        }
        Some(Self { regular, fallback })
    }

    fn contains(&self, chart: &Chart, t: &Tri, station: f64) -> bool {
        let Surface::Side { axis, off, chords, .. } = &chart.surface else { return false };
        if chords.iter().any(|c| t.p.into_iter().all(|p| c.contains(p, SURFACE_TOL))) {
            return true;
        }
        [&self.regular, &self.fallback].into_iter().any(|cuts| {
            let next = cuts.partition_point(|&s| s <= station);
            let Some((&a, &b)) = next.checked_sub(1).and_then(|i| cuts.get(i)).zip(cuts.get(next)) else { return false };
            let (a, b) = (axis.at(a, *off), axis.at(b, *off));
            t.p.into_iter().all(|p| geom::dist_to_segment(P2(p[0], p[1]), a, b) <= SURFACE_TOL)
        })
    }
}

/// A circular side whose prism stations cannot be recovered from its chart still
/// needs a length tolerance derived from its as-built radius and chord angle.
fn chord_sagitta(axis: &Axis, face_radius: f64, axis_radius: f64) -> f64 {
    let stations = axis.stations(0.0, axis.length());
    let largest = stations.windows(2).map(|p| p[1] - p[0]).fold(0.0, f64::max);
    // 1 - cos(theta / 2) = 2 sin²(theta / 4), stable for short chords.
    2.0 * face_radius * (largest / axis_radius / 4.0).sin().powi(2)
}

struct HostSurface {
    chart: Chart,
    wall_chords: Option<WallChords>,
    chord_slack: f64,
}

impl HostSurface {
    fn new(m: &Model, host: Id, chart: Chart) -> Self {
        let wall_chords = WallChords::new(m, host, &chart);
        let chord_slack = match &chart.surface {
            Surface::Side { axis, off, .. } if wall_chords.is_none() => {
                axis.arc().map_or(0.0, |(_, r, _, sweep)| chord_sagitta(axis, r - sweep.signum() * off, r))
            }
            Surface::Round { radius, .. } => radius * (1.0 - (std::f64::consts::PI / 24.0).cos()),
            _ => 0.0,
        } + SURFACE_TOL;
        Self { chart, wall_chords, chord_slack }
    }
}

pub(super) struct SurfacePhoto {
    id: Id,
    surface: Arc<HostSurface>,
    image: Photo,
}

impl SurfacePhoto {
    fn covers_triangle(&self, t: &Tri, cam: &Camera) -> bool {
        let chart = &self.surface.chart;
        let [a, b, c] = t.p;
        let mid = mul(add(add(a, b), c), 1.0 / 3.0);
        let q = chart.uv(mid);
        let n = chart.normal(q);
        let face = unit(cross(sub(b, a), sub(c, a)));
        let alignment = dot(n, face);
        let curved_wall = matches!(&chart.surface, Surface::Side { axis, .. } if axis.arc().is_some());
        // Outward winding distinguishes opposite sides, even when the sagitta
        // of a long chord is larger than the wall is thick.
        let alignment = if curved_wall { alignment } else { alignment.abs() };
        if dot(n, cam.toward(mid)) <= 1e-6 || alignment < 0.8 {
            return false;
        }
        let [lo, hi] = self.image.bounds;
        let uv = t.p.map(|p| chart.uv(p));
        if uv.iter().all(|p| p.1 < lo.1) || uv.iter().all(|p| p.1 > hi.1) {
            return false;
        }
        if chart.period().is_none() && (uv.iter().all(|p| p.0 < lo.0) || uv.iter().all(|p| p.0 > hi.0)) {
            return false;
        }
        if let Some(chords) = &self.surface.wall_chords {
            return chords.contains(chart, t, q.0);
        }
        // Verify the surface at interior points. At a crease the chart
        // normal at a shared vertex can belong to the adjoining facet.
        let on_face = |p| {
            let at = chart.uv(p);
            let d = sub(chart.patch_point(at, q.1), p);
            dot(d, d) <= self.surface.chord_slack * self.surface.chord_slack
        };
        on_face(mid) && t.p.into_iter().all(|p| on_face(add(mid, mul(sub(p, mid), 0.9))))
    }

    fn sample(&self, p: P3, under: [u8; 4]) -> [u8; 4] {
        let chart = &self.surface.chart;
        let uv = chart.uv(p);
        self.image.sample(uv, chart.period()).map_or(under, |c| self.image.over(c, under))
    }
}

pub(super) type Photos = BTreeMap<Id, Arc<[SurfacePhoto]>>;

pub(super) fn all(m: &Model, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Photos> {
    let ids = m.rare("faceimage").into_iter().filter_map(|id| {
        let Element::FaceImage(a) = m.elements.get(id)? else { return None };
        Some((id, m.elements.id(a.host)?, a))
    });
    prepare(m, ids, cancelled)
}

fn prepare<'a>(
    m: &Model,
    photos: impl Iterator<Item = (Id, Id, &'a crate::face_image::FaceImage)>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<Photos> {
    let mut charts = BTreeMap::new();
    let mut by_host: BTreeMap<Id, Vec<SurfacePhoto>> = BTreeMap::new();
    for (id, host, a) in photos {
        if cancelled() {
            return None;
        }
        let Some(image) = Photo::new(a) else { continue };
        let surface = charts
            .entry((host, a.face))
            .or_insert_with(|| m.face_chart(a.host, a.face).map(|chart| Arc::new(HostSurface::new(m, host, chart))));
        if let Some(surface) = surface {
            by_host.entry(host).or_default().push(SurfacePhoto { id, surface: Arc::clone(surface), image });
        }
    }
    let mut out = Photos::new();
    for (host, photos) in by_host {
        let photos: Arc<[_]> = photos.into();
        // Parts use the original host's chart. Only visible triangles that lie on that face receive the photo.
        for owner in std::iter::once(host).chain(m.parts_of(host)) {
            if cancelled() {
                return None;
            }
            out.insert(owner, Arc::clone(&photos));
        }
    }
    Some(out)
}

#[derive(Default)]
pub(super) struct ProjectedPhotos<'a>(HashMap<usize, Vec<&'a SurfacePhoto>>);

impl<'a> ProjectedPhotos<'a> {
    fn add(&mut self, i: usize, t: &Tri, photos: &'a [SurfacePhoto], cam: &Camera, look: &Look) {
        if !look.shows(t.owner) {
            return;
        }
        let photos: Vec<_> = photos.iter().filter(|p| look.shows(p.id) && p.covers_triangle(t, cam)).collect();
        if !photos.is_empty() {
            self.0.insert(i, photos);
        }
    }

    pub(super) fn in_scene(scene: &'a Scene, cam: &Camera, look: &Look, cancelled: &(dyn Fn() -> bool + Sync)) -> Self {
        let mut out = Self::default();
        for (&owner, photos) in &scene.face_images {
            if !look.shows(owner) || !photos.iter().any(|p| look.shows(p.id)) {
                continue;
            }
            if let Ok(span) = scene.spans.binary_search_by_key(&owner, |s| s.id) {
                for i in scene.spans[span].at.clone() {
                    if cancelled() {
                        return Self::default();
                    }
                    if let Some(t) = scene.tris.get(i) {
                        out.add(i, &t, photos, cam, look);
                    }
                }
            }
        }
        out
    }

    fn sample(&self, i: usize, point: impl FnOnce() -> P3, under: [u8; 4]) -> [u8; 4] {
        let Some(photos) = self.0.get(&i) else { return under };
        let p = point();
        photos.iter().fold(under, |px, photo| photo.sample(p, px))
    }

    pub(super) fn colour(&self, i: usize, point: impl FnOnce() -> P3, base: Rgb) -> Rgb {
        if self.0.is_empty() {
            return base;
        }
        let [r, g, b, _] = self.sample(i, point, [base.0, base.1, base.2, 255]);
        Rgb(r, g, b)
    }
}

impl Scene {
    /// Raster overlay for a section or elevation, from the same clipped solid triangles its base picture draws.
    pub(crate) fn section_face_images(
        &self,
        m: &Model,
        view: View,
        cam: &Camera,
        clip: &Clip,
        look: &Look,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Option<Vec<Prim>> {
        let photos = prepare(m, face_image::visible(m, look), cancelled)?;
        if photos.is_empty() {
            return Some(Vec::new());
        }
        let mut selected = ProjectedPhotos::default();
        for (i, t) in self.tris.iter().enumerate() {
            if i % 4096 == 0 && cancelled() {
                return None;
            }
            if let Some(p) = photos.get(&t.owner) {
                selected.add(i, &t, p, cam, look);
            }
        }
        let view = View { width: view.width.min(super::MAX_SIDE), height: view.height.min(super::MAX_SIDE), ..view };
        let project = cam.projection();
        let bounds = selected.0.keys().filter_map(|&i| self.tris.get(i)).flat_map(|t| t.p).map(|p| {
            let (x, y, _) = project(p);
            P2(x, y)
        });
        let Some([(x0, y0), (x1, y1)]) = face_image::pixel_bounds(&view, bounds) else { return Some(Vec::new()) };
        // Include neighboring pixels used by the hidden-line edge test.
        let (x0, y0) = (x0.saturating_sub(2), y0.saturating_sub(2));
        let (x1, y1) = ((x1 + 2).min(view.width as usize), (y1 + 2).min(view.height as usize));
        let (w, h) = (x1 - x0, y1 - y0);
        // Crop the work to the projected host surfaces while preserving their
        // exact pixel positions in the larger section camera.
        let shift = ((x0 + x1) as f64 * 0.5, (y0 + y1) as f64 * 0.5);
        let cam = Camera { target: cam.unproject(shift), width: w as u32, height: h as u32, ..*cam };
        let clip = Clip { x: (clip.x.0 - x0 as f64, clip.x.1 - x0 as f64), y: (clip.y.0 - y0 as f64, clip.y.1 - y0 as f64), ..*clip };
        let mut depth = vec![f32::NEG_INFINITY; w * h];
        let mut hits = vec![u32::MAX; w * h];
        let model_surface = |t: &Tri| {
            t.seen_in(look)
                && look.forms_show(t.vis, false)
                && !t.face_ink()
                && !matches!(m.elements.get(t.owner), Some(Element::SurveyArea(_) | Element::Mass(_)))
        };
        // The rasterizer walks depth, ownership and lighting buffers in
        // lockstep, even when the pass has no corner lighting to write.
        self.raster_cancellable(
            (&cam, Some(&clip), None),
            (w, h),
            model_surface,
            None,
            &|_| None,
            (&mut depth, &mut hits, &mut vec![0.0; w * h]),
            cancelled,
        );
        if cancelled() {
            return None;
        }
        let first = self.tris.len();
        drop(self.dots(
            (&cam, Some(&clip), None),
            (w, h),
            |s| look.shows(s.owner),
            (look.is_plain(), look, &[]),
            (&mut depth, &mut hits),
            cancelled,
        ));
        let plane = |k| hits.get(k).and_then(|&t| self.planes.get(t as usize)).map(|&p| p as usize);
        let dot = |k: usize| hits.get(k).is_some_and(|&t| t != u32::MAX && t as usize >= first);
        let point = cam.unprojection();
        let sample = |k| {
            if edge_at(k, (w, h), &plane, &dot) {
                return [0; 4];
            }
            selected.sample(hits[k] as usize, || point(pixel_centre(k, w), f64::from(depth[k])), [0; 4])
        };
        let mut rgba = per_pixel((w, h), [0; 4], &sample, cancelled);
        for st in &self.strokes {
            if !look.shows(st.owner) || !look.forms_show(st.vis, false) || look.line_edge(st.owner, st.sub, super::EDGE).is_none() {
                continue;
            }
            if let Some(ends) = super::projected_stroke(&cam, None, Some(&clip), st.ends) {
                super::outline(ends, (w, h), 1, &|z| cam.slack(1.5, z), &depth, |k| rgba[k] = [0; 4]);
            }
        }
        let shown = rgba.iter().any(|p| p[3] != 0);
        let prims = if shown { vec![face_image::image((x0, y0), (w, h), rgba.into_flattened())] } else { Vec::new() };
        (!cancelled()).then_some(prims)
    }
}

pub(super) fn pixel_centre(pixel: usize, width: usize) -> (f64, f64) {
    ((pixel % width) as f64 + 0.5, (pixel / width) as f64 + 0.5)
}
