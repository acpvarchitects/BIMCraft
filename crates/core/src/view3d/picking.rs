//! Depth-ordered project owners beneath a pointer, including those covered by another owner.
use super::*;

/// One project owner under the pointer. Its projected edges let the view light it through the covering geometry.
#[derive(Clone, Debug)]
pub struct PickCandidate {
    pub id: Id,
    pub edges: Vec<[P2; 2]>,
    depth: f64,
}

/// Projection for the outlines used to pick and highlight a component's shared nested instances.
pub struct NestedProjection<'a> {
    project: Projector,
    section: Option<(Clip, [P2; 2])>,
    section_box: Option<(P3, P3)>,
    forms: crate::family::visibility::FormView,
    filled_caps: Option<&'a Caps>,
    pixels_per_point: f64,
}

impl<'a> NestedProjection<'a> {
    /// What the parallel camera and clip of a section or elevation keep, in the camera's own pixels.
    pub(crate) fn section(camera: &Camera, clip: Clip, line: [P2; 2], forms: crate::family::visibility::FormView) -> Self {
        Self {
            project: camera.projector(),
            section: Some((clip, line)),
            section_box: None,
            forms,
            filled_caps: None,
            pixels_per_point: 1.0,
        }
    }

    /// What an orbit camera and its section box keep, in points from the corner of the view.
    pub fn orbit(camera: &Camera, look: &Look, pixels_per_point: f32, filled_caps: Option<&'a Caps>) -> Self {
        Self {
            project: camera.projector(),
            section: None,
            section_box: look.section_box(),
            forms: look.forms(),
            filled_caps,
            pixels_per_point: f64::from(pixels_per_point),
        }
    }

    pub(crate) fn has_cap_for(&self, host: Id) -> bool {
        self.filled_caps.is_some_and(|caps| caps.tris.iter().any(|tri| tri.owner == host))
    }

    /// What a component's piece can be picked by: its visible projection or, for a cut-only piece, the section's poché.
    pub(crate) fn piece(&self, triangles: &[[P3; 3]], vis: u32, cuttable: bool, box_filled: bool) -> Vec<Vec<P2>> {
        if !self.forms.shows(vis, false) {
            return self
                .section
                .filter(|_| cuttable && self.forms.shows(vis, true))
                .map_or_else(Vec::new, |(clip, line)| self.section_cut(triangles, clip, line));
        }
        let hull = geom::hull(self.project_piece(triangles, box_filled && self.forms.shows(vis, true)));
        if hull.len() > 2 { vec![hull] } else { Vec::new() }
    }

    fn section_cut(&self, triangles: &[[P3; 3]], clip: Clip, [start, end]: [P2; 2]) -> Vec<Vec<P2>> {
        let along = (end - start).unit();
        let (first, last) = if clip.x.0.is_finite() {
            (0., start.dist(end))
        } else {
            triangles
                .iter()
                .flatten()
                .map(|p| (P2(p[0], p[1]) - start).dot(along))
                .fold((0.0_f64, 0.0_f64), |(lo, hi), at| (lo.min(at), hi.max(at)))
        };
        let origin = start + along * first;
        // Use the same sliced regions as the drawing. Keep separate regions so a gap in the cut stays unpickable.
        mesh_cuts(triangles, origin, along, last - first)
            .into_iter()
            .filter_map(|ring| {
                let pixels: Vec<_> = ring
                    .into_iter()
                    .map(|P2(s, z)| {
                        let at = origin + along * s;
                        let (x, y, _) = self.project.at([at.0, at.1, z]);
                        P2(x, y)
                    })
                    .collect();
                let kept = geom::clip(&geom::clip(&pixels, |q| q.1 - clip.y.0), |q| clip.y.1 - q.1);
                (kept.len() > 2 && geom::area(&kept).abs() > 1e-6).then_some(kept)
            })
            .collect()
    }

    /// Project the retained parts of a solid's triangles, including intersections with the clip planes.
    fn project_piece(&self, triangles: &[[P3; 3]], fill_caps: bool) -> Vec<P2> {
        const CORNERS: [P2; 3] = [P2(0.0, 0.0), P2(1.0, 0.0), P2(0.0, 1.0)];
        let caps = self.section_box.filter(|_| fill_caps).map_or_else(Vec::new, |cut| caps::mesh_box_caps(triangles, cut));
        let mut points = Vec::new();
        for &tri in triangles.iter().chain(&caps) {
            // Clip in barycentric coordinates. Distances to each plane interpolate linearly
            // across the triangle, including the section's screen crop in a parallel camera.
            let mut ring: Option<Vec<P2>> = None;
            let mut keep = |[a, b, c]: [f64; 3]| {
                if [a, b, c].iter().any(|d| *d < 0.0) {
                    ring = Some(geom::clip(ring.as_deref().unwrap_or(&CORNERS), |P2(u, v)| a + (b - a) * u + (c - a) * v));
                }
            };
            if let Some((clip, _)) = self.section {
                let px = tri.map(|p| self.project.at(p));
                keep(px.map(|(_, _, z)| clip.near - z));
                if let Some(far) = clip.far {
                    keep(px.map(|(_, _, z)| z - (clip.near - far)));
                }
                keep(px.map(|(x, _, _)| x - clip.x.0));
                keep(px.map(|(x, _, _)| clip.x.1 - x));
                keep(px.map(|(_, y, _)| y - clip.y.0));
                keep(px.map(|(_, y, _)| clip.y.1 - y));
            }
            if let Some((lo, hi)) = self.section_box {
                for axis in 0..3 {
                    keep(tri.map(|p| p[axis] - lo[axis]));
                    keep(tri.map(|p| hi[axis] - p[axis]));
                }
            }
            if self.project.eye.is_some() {
                keep(tri.map(|p| self.project.ahead(p) - NEAR));
            }
            let [a, b, c] = tri;
            points.extend(ring.as_deref().unwrap_or(&CORNERS).iter().filter_map(|&P2(u, v)| {
                let p = add(a, add(mul(sub(b, a), u), mul(sub(c, a), v)));
                let (x, y, _) = self.project.at(p);
                let q = P2(x / self.pixels_per_point, y / self.pixels_per_point);
                q.is_finite().then_some(q)
            }));
        }
        points
    }
}

struct Ray<'a> {
    camera: &'a Camera,
    section: Option<&'a Clip>,
    look: &'a Look,
    boxed: Option<Boxed>,
    at: P2,
    project: Projector,
    hits: BTreeMap<Id, PickCandidate>,
}

impl<'a> Ray<'a> {
    fn new(camera: &'a Camera, section: Option<&'a Clip>, look: &'a Look, (x, y): (f64, f64)) -> Self {
        let boxed = look.section_box().filter(|_| section.is_none()).map(|b| Boxed::new(camera, b));
        Self { camera, section, look, boxed, at: P2(x.floor() + 0.5, y.floor() + 0.5), project: camera.projector(), hits: BTreeMap::new() }
    }

    fn may_hit(&self, bounds: &[P3; 2]) -> bool {
        let P2(x, y) = self.at;
        Tiles::screen(&self.project, bounds).is_none_or(|[x0, x1, y0, y1, ..]| x >= x0 - 3. && x <= x1 + 3. && y >= y0 - 3. && y <= y1 + 3.)
    }

    fn contains(&self, x: f64, y: f64, depth: f64) -> bool {
        depth.is_finite()
            && match self.section {
                Some(c) => {
                    depth <= c.near
                        && c.far.is_none_or(|far| depth >= c.near - far)
                        && (c.x.0..=c.x.1).contains(&x)
                        && (c.y.0..=c.y.1).contains(&y)
                }
                None => self.boxed.as_ref().is_none_or(|b| b.keeps(x, y, depth)),
            }
    }

    fn face_depth(&self, points: &[P3; 3]) -> Option<f64> {
        let (parts, count) = self.project.in_front(points);
        let at = (self.at.0, self.at.1);
        parts[..count]
            .iter()
            .filter_map(|weights| {
                let tri = weighed(points, weights).map(|p| self.project.at(p));
                geom::depth_at(tri, at).filter(|z| self.contains(at.0, at.1, *z))
            })
            .max_by(f64::total_cmp)
    }

    /// Clip the line in the same camera, section range and crop that produced the picture.
    fn projected_line(&self, ends: [P3; 2]) -> Option<(Px, Px)> {
        let [a, b] = match self.section {
            Some(_) => ends,
            None => self.boxed.as_ref().map_or(Some(ends), |b| within(ends[0], ends[1], (b.lo, b.hi)))?,
        };
        let [a, b] = self.camera.in_front(a, b)?;
        let segment = (self.project.at(a), self.project.at(b));
        self.section.map_or(Some(segment), |c| kept_in_depth(segment, c))
    }

    fn line(&self, ends: [P3; 2]) -> Option<([P2; 2], f64)> {
        let (a, b) = self.projected_line(ends)?;
        let (p, q) = (P2(a.0, a.1), P2(b.0, b.1));
        let (lo, hi) = self
            .section
            .map_or((P2(0., 0.), P2(self.camera.width.into(), self.camera.height.into())), |c| (P2(c.x.0, c.y.0), P2(c.x.1, c.y.1)));
        let (start, end) = clip(p, q, lo, hi)?;
        let t = geom::param_on_segment(self.at, p, q);
        Some(([start, end], a.2 + (b.2 - a.2) * t))
    }

    fn wire_hit(&self, [a, b]: [P2; 2]) -> bool {
        let at = (self.at.0.floor() as i64, self.at.1.floor() as i64);
        geom::dist_to_segment(self.at, a, b) <= 4. && wire_pixels(a, b).any(|(x, y)| (x - at.0).abs() <= 2 && (y - at.1).abs() <= 2)
    }

    fn line_depth(&self, ends: [P3; 2], wide: u8) -> Option<f64> {
        if self.section.is_none() && self.look.style() == VisualStyle::Wireframe {
            let (line, z) = self.line(ends)?;
            return self.wire_hit(line).then_some(z);
        }
        let (a, b) = self.projected_line(ends)?;
        if geom::dist_to_segment(self.at, P2(a.0, a.1), P2(b.0, b.1)) > 2. {
            return None;
        }
        let size = (self.camera.width as usize, self.camera.height as usize);
        let pixel = self.at.1.floor() as usize * size.0 + self.at.0.floor() as usize;
        let mut depth: Option<f64> = None;
        outline_samples(a, b, size, wide, |k, z| {
            if k == pixel && self.contains(self.at.0, self.at.1, z) {
                depth = Some(depth.map_or(z, |d| d.max(z)));
            }
        });
        depth
    }

    fn add(&mut self, id: Id, depth: f64, lines: Vec<[P2; 2]>) {
        let h = self.hits.entry(id).or_insert_with(|| PickCandidate { id, depth, edges: Vec::new() });
        h.depth = h.depth.max(depth);
        h.edges.extend(lines);
    }

    fn owner(&mut self, id: Id, triangles: &[Tri]) {
        if crate::link::is_linked(id) || !self.look.shows(id) {
            return;
        }
        let wire = self.section.is_none() && self.look.style() == VisualStyle::Wireframe;
        let shown = |t: &&Tri| t.seen_in(self.look) && self.look.forms_show(t.vis, false);
        let mut depth =
            if wire { None } else { triangles.iter().filter(shown).filter_map(|t| self.face_depth(&t.p)).max_by(f64::total_cmp) };
        if depth.is_none() && !wire {
            return;
        }
        // Restrict edge extraction to this actual occurrence so coincident outlines keep both identities.
        let mut part = Scene::bare(triangles.iter().filter(shown).copied().collect());
        part.planes = planes(&part.tris.clone().into_list()).into_iter().map(super::plane_number).collect();
        let lines: Vec<_> = part.edges().iter().filter_map(|(_, seg)| self.line(*seg)).collect();
        if wire {
            depth = lines.iter().filter(|(line, _)| self.wire_hit(*line)).map(|(_, z)| *z).max_by(f64::total_cmp);
        }
        if let Some(z) = depth {
            self.add(id, z, lines.into_iter().map(|(line, _)| line).collect());
        }
    }

    fn strokes(&mut self, strokes: &[Stroke]) {
        let mut lines: BTreeMap<Id, Vec<[P2; 2]>> = BTreeMap::new();
        let mut depths: BTreeMap<Id, f64> = BTreeMap::new();
        for s in strokes {
            if !crate::link::is_linked(s.owner)
                && self.look.shows(s.owner)
                && self.look.forms_show(s.vis, false)
                && self.look.line_edge(s.owner, s.sub, EDGE).is_some()
                && let Some((line, _)) = self.line(s.ends)
            {
                lines.entry(s.owner).or_default().push(line);
                if let Some(z) = self.line_depth(s.ends, 1) {
                    depths.entry(s.owner).and_modify(|d| *d = d.max(z)).or_insert(z);
                }
            }
        }
        for (id, z) in depths {
            self.add(id, z, lines.remove(&id).unwrap_or_default());
        }
    }

    fn scans(&mut self, scans: &[Scan]) {
        let kept: Vec<_> = scans.iter().filter(|s| self.look.shows(s.owner)).collect();
        let step = every(kept.iter().map(|s| s.points.len()).sum());
        for scan in kept {
            if crate::link::is_linked(scan.owner) {
                continue;
            }
            let target = (self.at.0.floor() as i64, self.at.1.floor() as i64);
            let z = scan
                .points
                .iter()
                .step_by(step)
                .filter_map(|p| {
                    let (x, y, z) = self.project.at(scan.place(*p));
                    let (px, py) = dot_at((x, y, z), (self.camera.width as usize, self.camera.height as usize))?;
                    ((px..px + DOT as i64).contains(&target.0) && (py..py + DOT as i64).contains(&target.1) && self.contains(x, y, z))
                        .then_some(z)
                })
                .max_by(f64::total_cmp);
            if let Some(z) = z {
                let mut outline = Vec::new();
                for i in 0..8 {
                    for bit in [1, 2, 4] {
                        if i & bit == 0
                            && let Some((line, _)) = self.line([scan.corners[i], scan.corners[i | bit]])
                        {
                            outline.push(line);
                        }
                    }
                }
                self.add(scan.owner, z, outline);
            }
        }
    }

    fn finish(self) -> Vec<PickCandidate> {
        let mut hits: Vec<_> = self.hits.into_values().collect();
        hits.sort_by(|a, b| b.depth.total_cmp(&a.depth).then(a.id.cmp(&b.id)));
        hits
    }
}

/// What kind of thing a [`PointerCandidate`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum PointerKind {
    /// A model line: a component's, as its family draws it, or one of a divided surface's grid.
    Line,
    /// An element's edge.
    Edge,
}

/// Something thin near the pointer that the camera sees ([`Scene::pointer_candidates`]): whose it is, which part of it, how far
/// from the pointer it passes and how near the camera it is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerCandidate {
    pub owner: Id,
    /// A part of the owner picked apart from it (none for its lines and edges, which pick the owner whole).
    pub part: Option<u32>,
    pub kind: PointerKind,
    /// How far from the pointer it passes, in pixels.
    pub off: f64,
    /// How near the camera it is at its point nearest the pointer, as the camera's projection gives depth.
    pub depth: f64,
}

impl PointerCandidate {
    /// What tells candidates apart: the owner and the part of it, so two parts of one owner stay two.
    pub fn key(&self) -> (Id, Option<u32>) {
        (self.owner, self.part)
    }
}

impl Scene {
    /// What a click at pixel `at` takes of the [`pointer_candidates`](Self::pointer_candidates) within `reach` pixels: as a plan
    /// picks a line near the pointer, so what is thin needn't be hit on its pixel. `under` is what the picture shows at the
    /// pixel itself, and how near the camera (infinitely near for what has no surface there, a level's mark or a line on its
    /// pixel, which then stays picked): a line on that or in front of it wins over it, an edge only in front of it and of
    /// another owner (an edge where two faces meet is not taken from the face under the pointer). Nothing in a wireframe,
    /// which picks its lines its own way.
    pub fn line_at(&self, cam: &Camera, at: (f64, f64), reach: f64, look: &Look, under: Option<(Id, f64)>) -> Option<PointerCandidate> {
        if look.style() == VisualStyle::Wireframe || under.is_some_and(|(_, z)| z == f64::INFINITY) {
            return None;
        }
        self.pointer_candidates(cam, at, reach, look).into_iter().find(|c| {
            under.is_none_or(|(id, z)| {
                let slack = cam.slack(1.5, z);
                match c.kind {
                    PointerKind::Edge => c.owner != id && c.depth > z + slack,
                    PointerKind::Line => c.depth + slack >= z,
                }
            })
        })
    }

    /// The thin things `look` shows within `reach` pixels of pixel `at` where the camera sees them (nothing nearer the camera
    /// hides them): the model lines and the elements' edges, nearest the pixel first, of as near the nearer the camera. What
    /// click, hover and Tab take near the pointer; another kind joins them by adding its own before the sort. Every one is
    /// listed: a caller that wants each once keeps the first of each [`key`](PointerCandidate::key).
    pub fn pointer_candidates(&self, cam: &Camera, at: (f64, f64), reach: f64, look: &Look) -> Vec<PointerCandidate> {
        self.candidates_on_screen(cam, at, reach, look).into_iter().map(|(c, _)| c).collect()
    }

    /// The [`pointer_candidates`](Self::pointer_candidates), each with its point nearest the pointer, in pixels.
    pub(super) fn candidates_on_screen(
        &self,
        cam: &Camera,
        at: (f64, f64),
        reach: f64,
        look: &Look,
    ) -> Vec<(PointerCandidate, (f64, f64))> {
        if look.style() == VisualStyle::Wireframe {
            return Vec::new();
        }
        let k = cam.projector();
        let pointer = P2(at.0, at.1);
        let seen = |(x, y, z): (f64, f64, f64)| self.unhidden((cam, &k), (x, y), look, z + 1.0 + 2.0 / cam.scale.max(1e-9), false);
        let line = |owner, off, depth| PointerCandidate { owner, part: None, kind: PointerKind::Line, off, depth };
        let mut near: Vec<(PointerCandidate, (f64, f64))> = self
            .strokes
            .iter()
            .filter(|s| {
                look.shows(s.owner)
                    && !crate::link::is_linked(s.owner)
                    && look.forms_show(s.vis, false)
                    && look.line_edge(s.owner, s.sub, EDGE).is_some()
            })
            .filter_map(|s| {
                let (a, b) = projected_stroke(cam, look.section_box(), None, s.ends)?;
                let (p, q) = (P2(a.0, a.1), P2(b.0, b.1));
                let off = geom::dist_to_segment(pointer, p, q);
                let t = geom::param_on_segment(pointer, p, q);
                let on = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t);
                (off <= reach && seen(on)).then(|| (line(s.owner, off, on.2), (on.0, on.1)))
            })
            .collect();
        let faces = self.seen_near(cam, at, reach, look, false);
        let edges = self.edges_seen(cam, at, reach, &faces, false);
        near.extend(self.edges_among(cam, at, reach, look, &edges, false).filter_map(|(i, _, p)| {
            let (x, y, z) = k.at(p);
            let owner = self.tris.get(i)?.owner;
            Some((PointerCandidate { owner, part: None, kind: PointerKind::Edge, off: (x - at.0).hypot(y - at.1), depth: z }, (x, y)))
        }));
        near.sort_by(|(a, _), (b, _)| a.off.total_cmp(&b.off).then(b.depth.total_cmp(&a.depth)));
        near
    }

    /// On Tab, resolve each distinct owner intersecting this pixel through the displayed 3D camera, nearest first.
    pub fn pick_all(&self, cam: &Camera, at: (f64, f64), look: &Look, caps: Option<&Caps>, tints: &[(Id, Rgb)]) -> Vec<PickCandidate> {
        if !(at.0 >= 0. && at.1 >= 0. && at.0 < f64::from(cam.width) && at.1 < f64::from(cam.height)) {
            return Vec::new();
        }
        let mut ray = Ray::new(cam, None, look, at);
        for span in &self.spans {
            if ray.may_hit(&span.bounds) {
                ray.owner(span.id, &self.tris.get(span.at.clone()).unwrap_or_default());
            }
        }
        ray.strokes(&self.strokes);
        if look.style() == VisualStyle::Wireframe {
            return ray.finish();
        }
        ray.scans(&self.scans);
        // Caps are already cut to the box. Level heads sit just outside its clipped datum corners.
        let bounded = ray.boxed.take().map(|b| levels_in(&self.levels, (b.lo, b.hi)));
        if let Some(caps) = caps.filter(|_| look.style() != VisualStyle::Wireframe) {
            let mut hit_caps = BTreeSet::new();
            for tri in &caps.tris {
                if look.shows(tri.owner)
                    && !crate::link::is_linked(tri.owner)
                    && let Some(z) = ray.face_depth(&tri.p)
                {
                    ray.add(tri.owner, z, Vec::new());
                    hit_caps.insert(tri.owner);
                }
            }
            for &(line, _, owner) in &caps.lines {
                if hit_caps.contains(&owner)
                    && let Some((edge, _)) = ray.line(line)
                    && let Some(candidate) = ray.hits.get_mut(&owner)
                {
                    candidate.edges.push(edge);
                }
            }
        }
        for mark in level_marks(bounded.as_deref().unwrap_or(&self.levels), cam, &|id| {
            look.shows(id).then(|| (EDGE, tints.iter().any(|(owner, _)| *owner == id)))
        }) {
            let lines: Vec<_> = mark.lines.iter().filter_map(|(s, _)| ray.line(*s)).collect();
            let [a, b, c, d] = mark.head;
            let z = ray
                .face_depth(&[a, b, c])
                .or_else(|| ray.face_depth(&[a, c, d]))
                .or_else(|| mark.lines.iter().filter_map(|(ends, wide)| ray.line_depth(*ends, *wide)).max_by(f64::total_cmp));
            if let Some(z) = z {
                ray.add(mark.id, z, lines.into_iter().map(|(line, _)| line).collect());
            }
        }
        ray.finish()
    }

    pub(crate) fn section_pick_all(
        m: &Model,
        (solids, ranges, placed, boxes): Work<'_>,
        (cam, clip, fine): (&Camera, &Clip, Option<SectionFine>),
        look: &Look,
        at: (f64, f64),
    ) -> Vec<PickCandidate> {
        if !(at.0 >= 0. && at.1 >= 0. && at.0 < f64::from(cam.width) && at.1 < f64::from(cam.height)) {
            return Vec::new();
        }
        let mut ray = Ray::new(cam, Some(clip), look, at);
        let mut components = crate::component_geometry::Components::for_section(m, fine);
        for ((id, _), bounds) in placed.iter().zip(boxes) {
            if !look.shows(*id) || matches!(m.elements.get(*id), Some(Element::Mass(_))) {
                continue;
            }
            let bounds = if fine.is_some() && matches!(m.elements.get(*id), Some(Element::Component(_))) {
                bounds.map(crate::family::fineness::finer_reach)
            } else {
                *bounds
            };
            if bounds.as_ref().is_some_and(|b| !ray.may_hit(b)) {
                continue;
            }
            let mut tris = Vec::new();
            section_object(m, *id, ranges.get(id).cloned().unwrap_or(0..0), solids, (look, None), &mut components, &mut tris);
            ray.owner(*id, &tris);
        }
        ray.strokes(&strokes_of(m));
        ray.scans(&scans_of(m));
        ray.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        engine::Session,
        render::{SectionWork, View, section_pick_all},
    };
    use serde_json::json;

    /// A component whose family is one model line, `name`'s, at height `z`, 1 m long along x about the component's point.
    fn line_at_height(s: &mut Session, name: &str, z: f64) -> Id {
        s.execute(
            "family",
            &json!({
                "name": name, "category": "generic", "types": {"A": {}},
                "model_lines": [{
                    "start": [-500, 0, z], "end": [500, 0, z],
                    "host": {"plane": crate::family::CENTER_FRONT_BACK.to_string()},
                }],
            }),
        )
        .unwrap();
        s.execute("component", &json!({"family": name, "at": [2500, 1400]})).unwrap()["id"].as_u64().unwrap()
    }

    /// Looking north at the model lines, a tenth of a pixel to the millimetre.
    fn north() -> Camera {
        Camera { azimuth: -90., elevation: 0., scale: 0.1, target: [2500., 1400., 1400.], width: 400, height: 320, lens: None }
    }

    /// What a click at `at` takes in the processor's picture of `scene`: a line near it, else what the pixel shows.
    fn click(scene: &Scene, cam: &Camera, look: &Look, at: (f64, f64)) -> Option<Id> {
        let image = scene.render_in(cam, &[], look);
        let hit = image.pick(at.0, at.1);
        let under = hit.map(|id| (id, scene.surface_in(&image, cam, at).map_or(f64::INFINITY, |s| cam.project(s.at).2)));
        scene.line_at(cam, at, 6., look, under).map(|c| c.owner).or(hit)
    }

    #[test]
    fn a_model_line_is_picked_within_the_reach_of_the_pointer_and_not_beyond_it() {
        let mut s = Session::new();
        let line = line_at_height(&mut s, "Stroke", 1400.);
        let scene = Scene::new(&s.model);
        let cam = north();
        let look = Look::of_3d(&s.model);
        let (x, y, _) = cam.project([2500., 1400., 1400.]);
        assert_eq!(click(&scene, &cam, &look, (x, y + 4.)), Some(line));
        assert_eq!(click(&scene, &cam, &look, (x - 30., y - 4.)), Some(line));
        assert_eq!(click(&scene, &cam, &look, (x, y + 10.)), None);
        assert_eq!(scene.line_at(&cam, (x, y + 4.), 2., &look, None), None, "within the reach given only");
        let near = scene.pointer_candidates(&cam, (x, y + 4.), 6., &look);
        assert_eq!(near.iter().map(|c| (c.key(), c.kind)).collect::<Vec<_>>(), [((line, None), PointerKind::Line)]);
        assert!((near[0].off - 4.).abs() < 0.6, "{} px off", near[0].off);
    }

    #[test]
    fn of_two_model_lines_near_the_pointer_the_nearer_on_screen_is_picked() {
        let mut s = Session::new();
        let low = line_at_height(&mut s, "Low", 1400.);
        // Six pixels above it on the screen.
        let high = line_at_height(&mut s, "High", 1460.);
        let scene = Scene::new(&s.model);
        let cam = north();
        let look = Look::of_3d(&s.model);
        let (x, y, _) = cam.project([2500., 1400., 1400.]);
        assert_eq!(click(&scene, &cam, &look, (x, y - 2.)), Some(low));
        assert_eq!(click(&scene, &cam, &look, (x, y - 4.)), Some(high));
        let ids: Vec<_> = scene.pointer_candidates(&cam, (x, y - 2.), 6., &look).into_iter().map(|c| c.owner).collect();
        assert_eq!(ids, [low, high]);
    }

    #[test]
    fn a_model_line_near_the_pointer_wins_over_the_wall_behind_it_but_not_through_the_wall_in_front() {
        let mut s = Session::new();
        let line = line_at_height(&mut s, "Stroke", 1400.);
        let behind = s.execute("wall", &json!({"points": [[0, 3000], [5000, 3000]]})).unwrap()["ids"][0].as_u64().unwrap();
        let cam = north();
        let (x, y, _) = cam.project([2500., 1400., 1400.]);
        let scene = Scene::new(&s.model);
        let look = Look::of_3d(&s.model);
        assert_eq!(scene.render_in(&cam, &[], &look).pick(x, y + 4.), Some(behind));
        assert_eq!(click(&scene, &cam, &look, (x, y + 4.)), Some(line));
        assert_eq!(click(&scene, &cam, &look, (x, y + 10.)), Some(behind));

        let front = s.execute("wall", &json!({"points": [[0, 200], [5000, 200]]})).unwrap()["ids"][0].as_u64().unwrap();
        let scene = Scene::new(&s.model);
        let look = Look::of_3d(&s.model);
        assert_eq!(click(&scene, &cam, &look, (x, y + 4.)), Some(front));
        assert_eq!(scene.line_at(&cam, (x, y + 4.), 6., &look, None), None, "hidden by the wall in front of it");
    }

    #[test]
    fn an_edge_near_the_pointer_picks_its_element_beside_it_but_not_over_another_face_it_meets() {
        let mut s = Session::new();
        let wall = s.execute("wall", &json!({"points": [[0, 200], [2500, 200]]})).unwrap()["ids"][0].as_u64().unwrap();
        let scene = Scene::new(&s.model);
        let cam = north();
        let look = Look::of_3d(&s.model);
        let (x, y, _) = cam.project([2500., 200., 1400.]);
        assert_eq!(scene.render_in(&cam, &[], &look).pick(x + 3., y), None);
        assert_eq!(click(&scene, &cam, &look, (x + 3., y)), Some(wall));
        assert_eq!(click(&scene, &cam, &look, (x + 10., y)), None);

        // A wall meeting it end to end, flush: on its face by the joint, it's what is picked.
        let next = s.execute("wall", &json!({"points": [[2500, 200], [5000, 200]]})).unwrap()["ids"][0].as_u64().unwrap();
        let scene = Scene::new(&s.model);
        let look = Look::of_3d(&s.model);
        assert_eq!(click(&scene, &cam, &look, (x + 3., y)), Some(next));
        assert_eq!(click(&scene, &cam, &look, (x - 3., y)), Some(wall));
    }

    #[test]
    fn tab_reaches_a_model_line_near_the_pointer() {
        // The Tab list takes the candidates near the pointer before what lies along its ray (the 3D view's overlay).
        let mut s = Session::new();
        let line = line_at_height(&mut s, "Stroke", 1400.);
        let behind = s.execute("wall", &json!({"points": [[1000, 3000], [4500, 3000]]})).unwrap()["ids"][0].as_u64().unwrap();
        let scene = Scene::new(&s.model);
        let cam = north();
        let look = Look::of_3d(&s.model);
        let (x, y, _) = cam.project([2500., 1400., 1400.]);
        let tab = |at| {
            let mut ids: Vec<Id> = Vec::new();
            let near = scene.pointer_candidates(&cam, at, 6., &look).into_iter().map(|c| c.owner);
            for id in near.chain(scene.pick_all(&cam, at, &look, None, &[]).into_iter().map(|c| c.id)) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            ids
        };
        assert_eq!(tab((x, y + 4.)), [line, behind]);
        assert_eq!(tab((x, y + 10.)), [behind]);
        // Beside a wall's end, its edge.
        let (ex, ey, _) = cam.project([1000., 3000., 1400.]);
        assert_eq!(tab((ex - 3., ey)), [behind]);
        assert!(tab((ex - 10., ey)).is_empty());
    }

    #[test]
    fn a_sections_picture_picks_a_line_near_the_pointer_where_it_shows_nothing() {
        let mut s = Session::new();
        let line = line_at_height(&mut s, "Stroke", 1400.);
        let section =
            s.execute("section", &json!({"start": [0, -400], "end": [5000, -400], "depth": 3200})).unwrap()["id"].as_u64().unwrap();
        let view = View { width: 400, height: 320, cx: 2500., cy: 1400., scale: 0.1, angle: 0. };
        let image = crate::render::section_picture(&s.model, section, view, &[]).unwrap();
        let (x, _) = view.px(P2(2500., 1400.));
        let x = f64::from(x);
        let y = (0..320).map(f64::from).find(|&y| image.pick(x, y + 0.5) == Some(line)).expect("the line is drawn") + 0.5;
        assert_eq!(image.pick(x, y + 4.), None);
        assert_eq!(image.pick_within(x, y + 4., 6.), Some(line));
        assert_eq!(image.pick_within(x, y - 4., 6.), Some(line));
        assert_eq!(image.pick_within(x, y + 10., 6.), None);
    }

    #[test]
    fn a_sections_picture_picks_an_elements_outline_as_far_on_every_side_of_it() {
        let mut s = Session::new();
        let wall = s.execute("wall", &json!({"points": [[1500, 1400], [3500, 1400]], "height": 1500})).unwrap()["ids"][0].as_u64().unwrap();
        let section =
            s.execute("section", &json!({"start": [0, -400], "end": [5000, -400], "depth": 3200})).unwrap()["id"].as_u64().unwrap();
        let view = View { width: 400, height: 320, cx: 2500., cy: 750., scale: 0.1, angle: 0. };
        let image = crate::render::section_picture(&s.model, section, view, &[]).unwrap();
        let corner = |x: f64, z: f64| view.px(P2(x, z));
        let ((left, top), (right, bottom)) = (corner(1500., 1500.), corner(3500., 0.));
        let (x, y) = view.px(P2(2500., 750.));
        for (dx, dy, side) in [(0., -1., (x, top)), (0., 1., (x, bottom)), (-1., 0., (left, y)), (1., 0., (right, y))] {
            let at = |off: f64| (f64::from(side.0) + dx * off, f64::from(side.1) + dy * off);
            let (near, far) = (at(4.), at(9.));
            assert_eq!(image.pick(near.0, near.1), None);
            assert_eq!(image.pick_within(near.0, near.1, 6.), Some(wall), "4 px off it, {dx} across and {dy} down");
            assert_eq!(image.pick_within(far.0, far.1, 6.), None, "9 px off it, {dx} across and {dy} down");
        }
    }

    #[test]
    fn a_perspective_section_box_admits_only_the_owners_at_the_projected_world_point() {
        let mut s = Session::new();
        let mut wall = |x| s.execute("wall", &json!({"points":[[x,-1600],[x,1600]]})).unwrap()["ids"][0].as_u64().unwrap();
        let near = wall(900);
        let far = wall(300);
        let clipped = wall(1500);
        let scene = Scene::new(&s.model);
        let cam = Camera::at([2000., 0., 1450.], [0., 0., 1450.], 50., 400, 320);
        let look = Look::default().with_section_box(Some(([-100., -500., 1000.], [1150., 500., 2000.])));
        let (x, y, _) = cam.project([900., 110., 1480.]);
        let ids: Vec<_> = scene.pick_all(&cam, (x, y), &look, None, &[]).into_iter().map(|c| c.id).collect();
        assert_eq!(ids, [near, far], "wall {clipped} is outside the displayed box");
    }

    #[test]
    fn the_ray_uses_the_level_head_at_the_clipped_corner_and_filled_cap_under_the_pixel() {
        let mut scene = Scene::bare(Vec::new());
        scene.levels = vec![(71, "Ground".into(), [[-5000., -5000., 0.], [5000., -5000., 0.], [5000., 5000., 0.], [-5000., 5000., 0.]])];
        let mut cam = Camera::at([5000., -6000., 4500.], [0., 0., 0.], 50., 800, 600);
        cam.lens = None;
        cam.scale = 0.5;
        let bx = ([-300., -200., -100.], [300., 200., 300.]);
        let look = Look::default().with_section_box(Some(bx));
        let marks = level_marks(&levels_in(&scene.levels, bx), &cam, &|_| Some((EDGE, false)));
        let head = marks[0].head.map(|p| cam.project(p));
        let (x, y) = ((head[0].0 + head[2].0) / 2., (head[0].1 + head[2].1) / 2.);
        assert!(scene.pick_all(&cam, (x, y), &look, None, &[]).iter().any(|c| c.id == 71));
        let tri = [[-100., -150., 300.], [200., -150., 300.], [100., 150., 300.]];
        let caps = Caps {
            tris: vec![CapTri { p: tri, owner: 89, color: EDGE, normal: [0., 0., 1.], cap: 1 }],
            lines: vec![([tri[0], tri[1]], EDGE, 89)],
        };
        let (x, y, _) = cam.project([80., 0., 300.]);
        let hit = scene.pick_all(&cam, (x, y), &look, Some(&caps), &[]).into_iter().find(|c| c.id == 89).unwrap();
        assert_eq!(hit.edges.len(), 1);
        assert!(scene.pick_all(&cam, (x, y), &look, None, &[]).iter().all(|c| c.id != 89));
    }

    #[test]
    fn each_overlapping_model_line_uses_the_same_shaded_or_wire_pixels_as_its_picture() {
        let mut s = Session::new();
        let mut cam = Camera::at([1000., 0., 0.], [0., 0., 0.], 50., 40, 40);
        cam.lens = None;
        cam.scale = 1.;
        let mut scene = Scene::bare(Vec::new());
        scene.strokes = [40, 41].map(|owner| Stroke { owner, ends: [[0., -14., -6.], [0., 12., 7.]], vis: 0, sub: None }).to_vec();
        for style in ["shaded", "wireframe"] {
            s.execute("visual_style", &json!({"style":style})).unwrap();
            let look = Look::of_3d(&s.model);
            let pic = scene.render_in(&cam, &[], &look);
            let mut pixels = 0;
            for y in 8..33 {
                for x in 2..38 {
                    let at = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                    let candidates = scene.pick_all(&cam, at, &look, None, &[]);
                    if pic.pick(at.0, at.1).is_some() {
                        pixels += 1;
                        assert_eq!(candidates.iter().map(|c| c.id).collect::<Vec<_>>(), [40, 41], "{style} at {at:?}");
                    } else {
                        assert!(candidates.is_empty(), "{style} at {at:?}");
                    }
                }
            }
            assert!(pixels > 15);
        }
    }

    #[test]
    fn a_section_ray_orders_the_walls_in_range_and_skips_hidden_and_clipped_owners() {
        let mut s = Session::new();
        let wall = |s: &mut Session, y| s.execute("wall", &json!({"points":[[0,y],[5000,y]]})).unwrap()["ids"][0].as_u64().unwrap();
        // Create the distant wall first, to distinguish depth order from element order.
        let far = wall(&mut s, 1400);
        let near = wall(&mut s, 200);
        let beyond = wall(&mut s, 4200);
        let before = wall(&mut s, -1500);
        let section = s.execute("section", &json!({"start":[0,-400],"end":[5000,-400],"depth":3200})).unwrap()["id"].as_u64().unwrap();
        let view = View { width: 400, height: 320, cx: 2500., cy: 1400., scale: 0.1, angle: 0. };
        let (x, y) = view.px(P2(2500., 1400.));
        let query = |m: &Model, work: &SectionWork| {
            section_pick_all(m, work, section, view, view, (x.into(), y.into())).into_iter().map(|c| c.id).collect::<Vec<_>>()
        };
        let work = SectionWork::new_deferred(&s.model);
        assert_eq!(query(&s.model, &work), [near, far], "walls {before} and {beyond} lie outside the cut range");
        let m = s.model_mut();
        let guid = m.guid(near);
        let Some(Element::Section(sec)) = m.elements.get_mut(section) else { panic!("section") };
        sec.graphics.elements.entry(guid).or_default().hidden = true;
        assert_eq!(query(m, &work), [far]);
    }
}
