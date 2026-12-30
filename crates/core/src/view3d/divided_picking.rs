//! Divided surfaces under the pointer. A divided surface is drawn only as its grid's lines, on a face of its mass. Near one of
//! those lines, over the face, the line is picked as a model line is ([`Scene::line_near`]), but only off a quarter of the
//! way into its cell, so that the middle of every cell stays the mass's however small the cells are on screen, and only over
//! its own mass, so that what stands flush on the face keeps its pick. In a section's picture, which leaves masses out, a
//! line within reach is picked where the pixel shows nothing ([`Image::pick_within`]). Over a cell, Tab offers the surface
//! right after its mass ([`Scene::pick_all_divided`]).
use super::*;
use crate::adaptive::divided::{CATEGORY, Grid};

/// How far, mm, a point of a mass's face may stand off the triangles a divided surface's face is drawn in and still be on it:
/// rounding's worth.
const ON_FACE: f64 = 1.0;

/// Whether element `id` of `m` is hosted in `host`, itself or by what it is hosted in: a window in a wall, a shared component
/// nested in one that stands on it.
fn hosted_in(m: &Model, id: Id, host: Id) -> bool {
    let up = |id: Id| match m.elements.get(id) {
        Some(Element::Nested(n)) => m.elements.id(n.host),
        _ => m.host_of(id),
    };
    // Hosts are few deep; a model read from a file could have them in a ring.
    std::iter::successors(up(id), |id| up(*id)).take(16).any(|id| id == host)
}

impl Scene {
    /// The divided surfaces of `m`, the model this scene is of, that `look` shows and whose grid covers the face of their mass
    /// at pixel `at`, over a cell or on a line: where the pointer's line of sight meets the mass nearest the camera, whatever
    /// stands in front of it, as Tab lists what lies along the line. Nothing in a wireframe, which draws no faces.
    pub fn divided_at(&self, m: &Model, cam: &Camera, at: (f64, f64), look: &Look) -> Vec<Id> {
        if look.style() == VisualStyle::Wireframe || !(at.0.is_finite() && at.1.is_finite()) {
            return Vec::new();
        }
        m.rare(CATEGORY).into_iter().filter(|id| self.divides_at(m, cam, at, look, *id)).collect()
    }

    /// [`pick_all`](Self::pick_all), Tab's list of what lies along the line of sight at pixel `at`, nearest first, with each
    /// divided surface [`divided_at`](Self::divided_at) finds there put right after its mass, as near as the face its grid
    /// lies on: over a cell, where no line of its grid is under the pointer, Tab then reaches the surface in its place among
    /// the rest, after what stands in front of its mass and before what stands behind it.
    pub fn pick_all_divided(
        &self,
        m: &Model,
        cam: &Camera,
        at: (f64, f64),
        look: &Look,
        caps: Option<&Caps>,
        tints: &[(Id, Rgb)],
    ) -> Vec<PickCandidate> {
        let mut list = self.pick_all(cam, at, look, caps, tints);
        for id in self.divided_at(m, cam, at, look) {
            let Some(Element::DividedSurface(d)) = m.elements.get(id) else { continue };
            let Some(mass) = m.elements.id(d.mass) else { continue };
            if list.iter().any(|c| c.id == id) {
                continue;
            }
            let Some(k) = list.iter().position(|c| c.id == mass) else { continue };
            let mut surface = list[k].clone();
            surface.id = id;
            surface.edges = self.grid_lines(cam, look, id, None).map(|(a, b)| [a, b]).collect();
            list.insert(k + 1, surface);
        }
        list
    }

    /// [`line_at`](Self::line_at) for the 3D view of `m`, the model this scene is of, with its divided surfaces' grid lines held
    /// to a rule of their own. Such a line lies on its mass's face, and the grid can cover the whole face with lines a few
    /// pixels apart: so it is picked only over its own mass's face that it divides, not from over the sky or another face
    /// beside it (there the mass's outline is the mass's), nor over what stands flush on the face, a panel or a wall, which
    /// keeps its pick; and only within a quarter of the way across its cell on screen, so the middle of every cell stays the
    /// mass's. With the mass hidden, the lines are picked over what is behind them as an edge is, and over nothing as a line
    /// is. Every other line and edge, as [`line_at`](Self::line_at) takes it, but for an edge of what the element under the
    /// pointer is hosted in: a wall's opening stands in front of its window's glass, which keeps its pick beside the rim.
    /// And a line that lies on the element under the pointer is picked as far on either side of it, though seen aslant the face
    /// is nearer the camera on one: what the view shows at the line itself says so.
    pub fn line_near(
        &self,
        m: &Model,
        cam: &Camera,
        at: (f64, f64),
        reach: f64,
        look: &Look,
        under: Option<(Id, f64)>,
    ) -> Option<PointerCandidate> {
        if look.style() == VisualStyle::Wireframe || under.is_some_and(|(_, z)| z == f64::INFINITY) {
            return None;
        }
        let slack = |z: f64| cam.slack(1.5, z);
        // Whether the pointer is near enough a divided surface's lines, over the right thing, found once for each surface:
        // small cells put many of its lines within reach.
        let mut near: BTreeMap<Id, bool> = BTreeMap::new();
        self.candidates_on_screen(cam, at, reach, look).into_iter().find_map(|(c, on)| {
            let grid = match (c.kind, m.elements.get(c.owner)) {
                (PointerKind::Line, Some(Element::DividedSurface(d))) => Some(d),
                _ => None,
            };
            let Some(d) = grid else {
                let taken = under.is_none_or(|(id, z)| match c.kind {
                    PointerKind::Edge => c.owner != id && c.depth > z + slack(z) && !hosted_in(m, id, c.owner),
                    PointerKind::Line => c.depth + slack(z) >= z || self.shows_at(cam, on, look, id),
                });
                return taken.then_some(c);
            };
            let mass = m.elements.id(d.mass);
            let over_mass = under.is_some_and(|(id, _)| Some(id) == mass);
            // Over its own face a line the camera sees needs no comparing in depth: seen aslant, the face under the pointer may be
            // much nearer the camera than the line a few pixels away on it.
            let in_front = over_mass || under.is_none_or(|(_, z)| c.depth > z + slack(z));
            let taken = in_front
                && *near.entry(c.owner).or_insert_with(|| {
                    if over_mass {
                        // The face of the grid under the pointer, whose lines alone bound the cell there.
                        self.face_under(m, cam, at, look, c.owner)
                            .is_some_and(|face| self.in_cell_reach(cam, at, look, c.owner, Some(&face)))
                    } else {
                        !mass.is_some_and(|id| look.shows(id)) && self.in_cell_reach(cam, at, look, c.owner, None)
                    }
                });
            taken.then_some(c)
        })
    }

    /// Whether what the view shows in front at pixel `at` is element `id`.
    fn shows_at(&self, cam: &Camera, at: (f64, f64), look: &Look, id: Id) -> bool {
        self.hit(cam, at, look).and_then(|(_, i)| self.tris.get(i)).is_some_and(|t| t.owner == id)
    }

    /// Whether divided surface `id` of `m` is one `look` shows whose grid covers its mass's face at pixel `at`
    /// ([`divided_at`](Self::divided_at)).
    fn divides_at(&self, m: &Model, cam: &Camera, at: (f64, f64), look: &Look, id: Id) -> bool {
        self.face_under(m, cam, at, look, id).is_some()
    }

    /// The face of divided surface `id`'s grid that covers its mass's face at pixel `at`, in the triangles the 3D view draws
    /// it in, where `look` shows the surface ([`divided_at`](Self::divided_at)).
    fn face_under(&self, m: &Model, cam: &Camera, at: (f64, f64), look: &Look, id: Id) -> Option<Vec<[P3; 3]>> {
        let Some(Element::DividedSurface(d)) = m.elements.get(id) else { return None };
        if !look.shows(id) || crate::link::is_linked(id) {
            return None;
        }
        let mass = m.elements.id(d.mass)?;
        let grid = Grid::of(m, d)?;
        // The mass's face nearest the camera at the pixel: the triangle there, and the middle of it.
        let hit = self
            .spans
            .iter()
            .filter(|s| s.id == mass)
            .filter_map(|s| self.hit_among(cam, at, look, s.at.clone()))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let tri = hit.and_then(|(_, i)| self.tris.get(i))?;
        let [a, b, c] = tri.p;
        let middle = mul(add(add(a, b), c), 1.0 / 3.0);
        grid.faces.iter().map(|f| drawn(*f, grid.strips).collect::<Vec<_>>()).find(|tris| tris.iter().any(|t| on(middle, t)))
    }

    /// Whether pixel `at` is within a quarter of the way across its cell from the nearest of divided surface `id`'s lines on
    /// screen: from that line, straight away from it, the next of its lines the pointer would cross is at least three times as
    /// far as the line is. Lines as the camera draws them, with nothing hiding them: the cell's far side need not be seen. With
    /// `face`, the grid's face under the pointer as [`face_under`](Self::face_under) gives it, only the lines on that face: a
    /// grid that runs round the mass draws its far faces' lines across the same pixels, behind it.
    fn in_cell_reach(&self, cam: &Camera, at: (f64, f64), look: &Look, id: Id, face: Option<&[[P3; 3]]>) -> bool {
        let p = P2(at.0, at.1);
        let lines: Vec<(P2, P2)> = self.grid_lines(cam, look, id, face).collect();
        let Some(&(a, b)) = lines.iter().min_by(|x, y| geom::dist_to_segment(p, x.0, x.1).total_cmp(&geom::dist_to_segment(p, y.0, y.1)))
        else {
            return false;
        };
        let off = geom::dist_to_segment(p, a, b);
        if off <= 1e-9 {
            return true;
        }
        let t = geom::param_on_segment(p, a, b);
        let q = P2(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let away = P2((p.0 - q.0) / off, (p.1 - q.1) / off);
        let across = lines.iter().filter_map(|&(a, b)| crossing(p, away, a, b)).min_by(f64::total_cmp);
        across.is_none_or(|far| 3.0 * off <= far)
    }

    /// Divided surface `id`'s lines as camera `cam` draws them in `look`'s section box, on screen; with `face`, only those on
    /// that face of its grid.
    fn grid_lines(&self, cam: &Camera, look: &Look, id: Id, face: Option<&[[P3; 3]]>) -> impl Iterator<Item = (P2, P2)> {
        let cut = look.section_box();
        let on_face = move |ends: &[P3; 2]| face.is_none_or(|tris| ends.iter().all(|e| tris.iter().any(|t| on(*e, t))));
        self.strokes
            .iter()
            .filter(move |s| s.owner == id && on_face(&s.ends))
            .filter_map(move |s| projected_stroke(cam, cut, None, s.ends))
            .map(|(a, b)| (P2(a.0, a.1), P2(b.0, b.1)))
    }
}

/// How far from `p` along `dir` (a unit vector) the ray from `p` crosses the segment from `a` to `b`, if it does ahead of `p`.
fn crossing(p: P2, dir: P2, a: P2, b: P2) -> Option<f64> {
    let cross = |x: P2, y: P2| x.0 * y.1 - x.1 * y.0;
    let e = P2(b.0 - a.0, b.1 - a.1);
    let den = cross(dir, e);
    if den.abs() < 1e-12 {
        return None;
    }
    let w = P2(a.0 - p.0, a.1 - p.1);
    let (t, s) = (cross(w, e) / den, cross(w, dir) / den);
    (t > 1e-6 && (0.0..=1.0).contains(&s)).then_some(t)
}

/// Face `c` of a divided surface, as [`Grid::faces`] holds it, in the triangles the 3D view draws its mass's side in.
fn drawn(c: [P3; 4], strips: usize) -> impl Iterator<Item = [P3; 3]> {
    let [b0, b1, t1, t0] = c;
    let plan = |p: P3| P2(p[0], p[1]);
    crate::massing::side((plan(b0), plan(b1)), (plan(t0), plan(t1)), (b0[2], t0[2]), strips)
}

/// Whether `p` is on triangle `t`: within [`ON_FACE`] of its plane, and inside it there.
fn on(p: P3, t: &[P3; 3]) -> bool {
    let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let n = cross(e1, e2);
    let nn = dot(n, n);
    if nn.is_nan() || nn <= 1e-12 {
        return false;
    }
    let w = sub(p, t[0]);
    let off = dot(w, n);
    if off * off > ON_FACE * ON_FACE * nn {
        return false;
    }
    // Where it falls in the plane, by the triangle's own two sides: inside where both weights and their sum are within 0 to 1.
    let (d11, d12, d22) = (dot(e1, e1), dot(e1, e2), dot(e2, e2));
    let (w1, w2) = (dot(w, e1), dot(w, e2));
    let det = d11 * d22 - d12 * d12;
    let (u, v) = ((d22 * w1 - d12 * w2) / det, (d11 * w2 - d12 * w1) / det);
    let hair = 1e-6;
    u >= -hair && v >= -hair && u + v <= 1.0 + hair
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Session;
    use crate::render::View;
    use serde_json::json;

    fn id(v: &serde_json::Value) -> Id {
        v.as_u64().unwrap_or_else(|| panic!("{v} is no id"))
    }

    /// A mass 6 m by 4 m and 9 m tall, its south face (on y = 0) divided six along and nine up: a line every metre each way.
    fn tower() -> (Session, Id, Id) {
        let mut s = Session::new();
        let made = s.execute("mass", &json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "height": 9000}));
        let mass = id(&made.unwrap()["id"]);
        let made = s.execute("divide_surface", &json!({"mass": mass, "faces": [0], "u": {"number": 6}, "v": {"number": 9}}));
        let surface = id(&made.unwrap()["ids"][0]);
        (s, mass, surface)
    }

    /// Looking north at the south face, 30 pixels to the metre.
    fn north() -> Camera {
        Camera { azimuth: -90., elevation: 0., scale: 0.03, target: [3000., 0., 4500.], width: 400, height: 320, lens: None }
    }

    /// What a click at `at` takes in the processor's picture of `scene`, the scene of `m`, as the 3D view takes it: a line near
    /// it, else what the pixel shows.
    fn click(m: &Model, scene: &Scene, cam: &Camera, look: &Look, at: (f64, f64)) -> Option<Id> {
        let image = scene.render_in(cam, &[], look);
        let hit = image.pick(at.0, at.1);
        let under = hit.map(|id| (id, scene.surface_in(&image, cam, at).map_or(f64::INFINITY, |s| cam.project(s.at).2)));
        scene.line_near(m, cam, at, 6., look, under).map(|c| c.owner).or(hit)
    }

    /// A wall 200 mm thick along the south face, its outer face 20 mm in front of the grid: flush with it, as a wall made by
    /// face stands, within the 1.5 pixels the 3D view takes for one depth.
    fn skin(s: &mut Session) -> Id {
        s.execute("type", &json!({"category": "wall", "name": "Skin", "thickness": 200})).unwrap();
        id(&s.execute("wall", &json!({"points": [[0, 80], [6000, 80]], "height": 9000, "type": "Skin"})).unwrap()["ids"][0])
    }

    #[test]
    fn a_divided_surfaces_grid_line_is_picked_within_reach_over_its_mass_and_its_cell_is_the_mass() {
        let (s, mass, surface) = tower();
        let scene = Scene::new(&s.model);
        let cam = north();
        let look = Look::of_3d(&s.model);
        // On the u line 4 m along, halfway up a cell.
        let (x, y, _) = cam.project([4000., 0., 6500.]);
        let image = scene.render_in(&cam, &[], &look);
        assert_eq!(image.pick(x + 3., y), Some(mass), "off the line's pixels the picture shows the mass");
        assert_eq!(click(&s.model, &scene, &cam, &look, (x + 3., y)), Some(surface));
        assert_eq!(click(&s.model, &scene, &cam, &look, (x - 3., y)), Some(surface));
        // A v line too, across the face.
        let (vx, vy, _) = cam.project([4500., 0., 6000.]);
        assert_eq!(click(&s.model, &scene, &cam, &look, (vx, vy - 4.)), Some(surface));
        // In the middle of a cell, 15 pixels from every line, the mass.
        let (cx, cy, _) = cam.project([4500., 0., 6500.]);
        assert_eq!(click(&s.model, &scene, &cam, &look, (cx, cy)), Some(mass));
        let near = scene.pointer_candidates(&cam, (x + 3., y), 6., &look);
        assert_eq!(near.first().map(|c| (c.key(), c.kind)), Some(((surface, None), PointerKind::Line)));
        assert!(scene.pointer_candidates(&cam, (cx, cy), 6., &look).iter().all(|c| c.owner != surface));
    }

    #[test]
    fn a_grid_line_on_a_face_seen_aslant_is_picked_as_far_on_either_side() {
        let (s, mass, surface) = tower();
        let scene = Scene::new(&s.model);
        let look = Look::of_3d(&s.model);
        // Cells some 21 pixels across: four pixels beside a line the face is over a hundred millimetres nearer the eye on one side.
        for azimuth in [-45., -135.] {
            let cam = Camera { azimuth, elevation: 20., ..north() };
            let (x, y, _) = cam.project([3000., 0., 4500.]);
            for dx in [-4., 4.] {
                assert_eq!(scene.render_in(&cam, &[], &look).pick(x + dx, y), Some(mass));
                assert_eq!(click(&s.model, &scene, &cam, &look, (x + dx, y)), Some(surface), "{dx} px beside it from {azimuth}");
            }
            let (cx, cy, _) = cam.project([3500., 0., 4500.]);
            assert_eq!(click(&s.model, &scene, &cam, &look, (cx, cy)), Some(mass), "the middle of a cell from {azimuth}");
        }
    }

    #[test]
    fn a_grid_line_is_not_picked_through_a_wall_in_front_of_it() {
        let (mut s, _, surface) = tower();
        let wall = id(&s.execute("wall", &json!({"points": [[0, -1000], [6000, -1000]], "height": 9500})).unwrap()["ids"][0]);
        let scene = Scene::new(&s.model);
        let cam = north();
        let look = Look::of_3d(&s.model);
        let (x, y, _) = cam.project([4000., 0., 6500.]);
        assert_eq!(click(&s.model, &scene, &cam, &look, (x + 3., y)), Some(wall));
        assert!(scene.pointer_candidates(&cam, (x + 3., y), 6., &look).iter().all(|c| c.owner != surface));
    }

    #[test]
    fn what_stands_flush_on_a_divided_face_keeps_its_pick_beside_a_grid_line() {
        let (mut s, _, surface) = tower();
        let wall = skin(&mut s);
        let scene = Scene::new(&s.model);
        let cam = north();
        let look = Look::of_3d(&s.model);
        let (x, y, _) = cam.project([4000., 0., 6500.]);
        assert_eq!(scene.render_in(&cam, &[], &look).pick(x + 3., y), Some(wall));
        // The line is seen through the wall's face, which is as near as it is: a model line would be taken there.
        assert!(scene.pointer_candidates(&cam, (x + 3., y), 6., &look).iter().any(|c| c.owner == surface));
        assert_eq!(click(&s.model, &scene, &cam, &look, (x + 3., y)), Some(wall));
        assert_eq!(click(&s.model, &scene, &cam, &look, (x - 3., y)), Some(wall));
    }

    #[test]
    fn a_panel_on_the_nodes_keeps_its_pick_beside_a_grid_line() {
        let (mut s, _, surface) = tower();
        s.execute("family", &json!({"name": "Panel", "types": {"A": {}}, "adaptive": crate::adaptive::four_point_panel()})).unwrap();
        let node = |u: u64, v: u64| json!({"on": "node", "surface": surface, "u": u, "v": v});
        let hosts = json!({"1": node(3, 5), "2": node(4, 5), "3": node(4, 6), "4": node(3, 6)});
        let made = s.execute("adaptive_place", &json!({"family": "Panel", "placements": [{"adaptive": {"hosts": hosts}}]}));
        let panel = id(&made.unwrap()["ids"][0]);
        let scene = Scene::new(&s.model);
        let cam = north();
        let look = Look::of_3d(&s.model);
        // Inside the panel's cell, three pixels from the line on its east side and from the one under it.
        let (x, y, _) = cam.project([4000., 0., 5500.]);
        assert_eq!(scene.render_in(&cam, &[], &look).pick(x - 3., y), Some(panel));
        assert_eq!(click(&s.model, &scene, &cam, &look, (x - 3., y)), Some(panel));
        let (x, y, _) = cam.project([3500., 0., 5000.]);
        assert_eq!(click(&s.model, &scene, &cam, &look, (x, y - 3.)), Some(panel));
    }

    #[test]
    fn where_cells_are_small_on_screen_the_middle_of_each_stays_the_mass() {
        let (s, mass, surface) = tower();
        let scene = Scene::new(&s.model);
        // Ten pixels to the metre: a cell is ten pixels across, less than twice the reach.
        let cam = Camera { scale: 0.01, ..north() };
        let look = Look::of_3d(&s.model);
        let (cx, cy, _) = cam.project([4500., 0., 6500.]);
        assert!(
            scene.pointer_candidates(&cam, (cx, cy), 6., &look).iter().any(|c| c.owner == surface),
            "a line is within reach of the middle of a cell"
        );
        assert_eq!(click(&s.model, &scene, &cam, &look, (cx, cy)), Some(mass));
        assert_eq!(click(&s.model, &scene, &cam, &look, (cx + 1.5, cy)), Some(mass), "still the middle half of the cell");
        // Within a quarter of the way across the cell, its line.
        let (x, y, _) = cam.project([4000., 0., 6500.]);
        assert_eq!(click(&s.model, &scene, &cam, &look, (x + 1.5, y)), Some(surface));
        assert_eq!(click(&s.model, &scene, &cam, &look, (x - 1.5, y)), Some(surface));
    }

    #[test]
    fn a_grid_round_the_mass_bounds_the_cell_in_front_by_the_front_faces_lines_alone() {
        let mut s = Session::new();
        let made = s.execute("mass", &json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "height": 9000}));
        let mass = id(&made.unwrap()["id"]);
        // All four faces as one surface, 20 m round: a u line every 2.5 m of the way, and v lines only at its top and bottom.
        let made = s.execute(
            "divide_surface",
            &json!({"mass": mass, "faces": [0, 1, 2, 3], "as_one": true, "u": {"number": 8}, "v": {"number": 1}}),
        );
        let surface = id(&made.unwrap()["ids"][0]);
        let Some(Element::DividedSurface(d)) = s.model.elements.get(surface) else { panic!("a divided surface") };
        let near = |a: P3, b: P3| (0..3).all(|i| (a[i] - b[i]).abs() < 1.0);
        let (lo, hi) = ([3500., 4000., 0.], [3500., 4000., 9000.]);
        let lines = Grid::of(&s.model, d).unwrap().lines();
        assert!(
            lines.iter().any(|[a, b]| (near(*a, lo) && near(*b, hi)) || (near(*a, hi) && near(*b, lo))),
            "a u line 3.5 m along the far face: {lines:?}"
        );
        let scene = Scene::new(&s.model);
        // Four pixels to the metre: the front face's cells are ten pixels across.
        let cam = Camera { scale: 0.004, ..north() };
        let look = Look::of_3d(&s.model);
        // The middle of the front cell from 2.5 m to 5 m along: the far face's line lies a pixel from it, behind the mass.
        let (cx, cy, _) = cam.project([3750., 0., 4500.]);
        let (bx, ..) = cam.project([3500., 4000., 4500.]);
        assert!((bx - cx).abs() <= 1.5, "{bx} {cx}");
        assert!(scene.pointer_candidates(&cam, (cx, cy), 6., &look).iter().any(|c| c.owner == surface));
        assert_eq!(click(&s.model, &scene, &cam, &look, (cx, cy)), Some(mass));
        let (x, y, _) = cam.project([2500., 0., 4500.]);
        assert_eq!(click(&s.model, &scene, &cam, &look, (x + 2., y)), Some(surface));
    }

    #[test]
    fn the_outline_of_a_divided_face_is_its_mass_from_outside_and_its_grid_line_from_inside() {
        let (s, mass, surface) = tower();
        let scene = Scene::new(&s.model);
        let cam = north();
        let look = Look::of_3d(&s.model);
        // Over the sky above the face's top, along it: over cells and over the ends of its u lines.
        for along in [500., 1000., 2500., 3000., 4000., 5500.] {
            let (x, y, _) = cam.project([along, 0., 9000.]);
            assert_eq!(click(&s.model, &scene, &cam, &look, (x, y - 3.)), Some(mass), "{along} mm along, above the face");
            assert_eq!(click(&s.model, &scene, &cam, &look, (x, y + 3.)), Some(surface), "{along} mm along, on the face");
        }
        // Beside its first u line, on the mass's west face seen aslant: not the face it divides.
        let aslant = Camera { azimuth: -120., ..cam };
        let (x, y, _) = aslant.project([0., 0., 4500.]);
        assert_eq!(scene.render_in(&aslant, &[], &look).pick(x - 3., y), Some(mass));
        assert_eq!(click(&s.model, &scene, &aslant, &look, (x - 3., y)), Some(mass));
    }

    #[test]
    fn tab_over_a_cell_lists_the_divided_surface_right_after_its_mass() {
        let (mut s, mass, surface) = tower();
        let front = id(&s.execute("wall", &json!({"points": [[0, -1000], [6000, -1000]], "height": 9500})).unwrap()["ids"][0]);
        let back = id(&s.execute("wall", &json!({"points": [[0, 5000], [6000, 5000]], "height": 9500})).unwrap()["ids"][0]);
        let scene = Scene::new(&s.model);
        let cam = north();
        let look = Look::of_3d(&s.model);
        let (x, y, _) = cam.project([4500., 0., 6500.]);
        let ids = |list: Vec<PickCandidate>| list.into_iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(ids(scene.pick_all(&cam, (x, y), &look, None, &[])), [front, mass, back]);
        let list = scene.pick_all_divided(&s.model, &cam, (x, y), &look, None, &[]);
        assert_eq!(list[2].edges.len(), 17, "lit by its grid's lines, seven up the face and ten across it");
        assert_eq!(ids(list), [front, mass, surface, back]);
    }

    #[test]
    fn over_a_cell_tab_finds_the_divided_surface_on_its_mass_and_nowhere_else() {
        let (mut s, _, surface) = tower();
        let cam = north();
        let cell = |cam: &Camera| {
            let (x, y, _) = cam.project([4500., 0., 6500.]);
            (x, y)
        };
        let scene = Scene::new(&s.model);
        let look = Look::of_3d(&s.model);
        assert_eq!(scene.divided_at(&s.model, &cam, cell(&cam), &look), [surface]);
        // On a line, too.
        let (x, y, _) = cam.project([4000., 0., 6500.]);
        assert_eq!(scene.divided_at(&s.model, &cam, (x, y), &look), [surface]);
        // Off the mass, nothing.
        let (x, y, _) = cam.project([4500., 0., 9600.]);
        assert!(scene.divided_at(&s.model, &cam, (x, y), &look).is_empty());
        // Looking south at the north face, which is not divided, nothing: the south face is behind it.
        let south = Camera { azimuth: 90., target: [3000., 4000., 4500.], ..cam };
        let (x, y, _) = south.project([3000., 4000., 4500.]);
        assert!(scene.divided_at(&s.model, &south, (x, y), &look).is_empty());
        // Behind a wall the cell is still along the line of sight, as Tab lists what lies along it.
        s.execute("wall", &json!({"points": [[0, -1000], [6000, -1000]], "height": 9500})).unwrap();
        let scene = Scene::new(&s.model);
        let look = Look::of_3d(&s.model);
        assert_eq!(scene.divided_at(&s.model, &cam, cell(&cam), &look), [surface]);
        // Not in a wireframe, which draws no faces; nor with its mass hidden in the view.
        s.execute("visual_style", &json!({"style": "wireframe"})).unwrap();
        assert!(scene.divided_at(&s.model, &cam, cell(&cam), &Look::of_3d(&s.model)).is_empty());
        s.execute("visual_style", &json!({"style": "shaded"})).unwrap();
        assert_eq!(scene.divided_at(&s.model, &cam, cell(&cam), &Look::of_3d(&s.model)), [surface]);
        s.execute("graphics", &json!({"view": "{3D}", "hide": ["mass"]})).unwrap();
        assert!(scene.divided_at(&s.model, &cam, cell(&cam), &Look::of_3d(&s.model)).is_empty(), "its mass hidden");
    }

    #[test]
    fn over_a_twisted_faces_cell_tab_finds_its_divided_surface() {
        let mut s = Session::new();
        // Its top turned an eighth of a turn: the 3D view draws its sides in flat strips.
        let top = json!([[-536, 2707], [3707, -1536], [6536, 1293], [2293, 5536]]);
        let made = s.execute("mass", &json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "top": top, "height": 9000}));
        let mass = id(&made.unwrap()["id"]);
        let made = s.execute("divide_surface", &json!({"mass": mass, "faces": [0], "u": {"number": 6}, "v": {"number": 9}}));
        let surface = id(&made.unwrap()["ids"][0]);
        let Some(Element::DividedSurface(d)) = s.model.elements.get(surface) else { panic!("a divided surface") };
        let grid = Grid::of(&s.model, d).unwrap();
        let scene = Scene::new(&s.model);
        let cam = north();
        let look = Look::of_3d(&s.model);
        // The middle of cells low, halfway and high up the face, between its nodes.
        for (i, j) in [(1, 1), (3, 4), (4, 7)] {
            let [a, b, c, e] = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(|(u, v)| grid.point(u, v).unwrap());
            let middle = mul(add(add(a, b), add(c, e)), 0.25);
            let (x, y, _) = cam.project(middle);
            assert_eq!(scene.divided_at(&s.model, &cam, (x, y), &look), [surface], "cell {i}, {j}");
            assert_eq!(click(&s.model, &scene, &cam, &look, (x, y)), Some(mass), "the middle of cell {i}, {j}");
            // Beside the u line on the cell's near side, halfway up it.
            let (x, y, _) = cam.project(mul(add(a, e), 0.5));
            assert_eq!(click(&s.model, &scene, &cam, &look, (x + 2., y)), Some(surface), "beside the line of cell {i}, {j}");
        }
    }

    #[test]
    fn a_sections_picture_picks_a_grid_line_near_the_pointer() {
        let (mut s, _, surface) = tower();
        let section = id(&s.execute("section", &json!({"start": [0, -400], "end": [6000, -400], "depth": 3200})).unwrap()["id"]);
        let view = View { width: 400, height: 320, cx: 3000., cy: 4500., scale: 0.03, angle: 0. };
        let image = crate::render::section_picture(&s.model, section, view, &[]).unwrap();
        // A row halfway up a cell, and the columns along it that draw the grid's u lines.
        let (_, y) = view.px(P2(3000., 6500.));
        let y = f64::from(y);
        let lines: Vec<f64> = (0..400).map(|x| f64::from(x) + 0.5).filter(|&x| image.pick(x, y) == Some(surface)).collect();
        assert!(lines.len() >= 5, "the inner u lines are drawn: {lines:?}");
        let x = lines[lines.len() / 2];
        // A section leaves the mass out: beside a line the picture shows nothing, and the line within reach is picked.
        assert_eq!(image.pick(x + 4., y), None);
        assert_eq!(image.pick_within(x + 4., y, 6.), Some(surface));
        assert_eq!(image.pick_within(x - 4., y, 6.), Some(surface));
        assert_eq!(image.pick_within(x + 12., y, 6.), None, "in the middle of a cell");
        // Over a wall flush on the face the wall, as in the 3D view.
        let flush = skin(&mut s);
        let image = crate::render::section_picture(&s.model, section, view, &[]).unwrap();
        assert_eq!(image.pick_within(x + 4., y, 6.), Some(flush));
        let cam = north();
        let scene = Scene::new(&s.model);
        let look = Look::of_3d(&s.model);
        let (x3, y3, _) = cam.project([4000., 0., 6500.]);
        assert_eq!(click(&s.model, &scene, &cam, &look, (x3 + 4., y3)), Some(flush));
        s.execute("delete", &json!({"ids": [flush]})).unwrap();
        // Over a wall in front of it, the wall.
        let wall = id(&s.execute("wall", &json!({"points": [[0, -250], [6000, -250]], "height": 6600})).unwrap()["ids"][0]);
        let image = crate::render::section_picture(&s.model, section, view, &[]).unwrap();
        let (_, low) = view.px(P2(3000., 6200.));
        assert_eq!(image.pick_within(x + 4., f64::from(low), 6.), Some(wall));
    }

    /// Every pixel of row `y` from `x0` to `x1` where the picture shows `shown`: what a click there takes.
    fn taken_along(m: &Model, scene: &Scene, cam: &Camera, look: &Look, y: f64, (x0, x1): (f64, f64), shown: Id) -> Vec<Id> {
        let image = scene.render_in(cam, &[], look);
        (0..=(x1 - x0) as usize)
            .map(|i| (x0 + i as f64, y))
            .filter(|at| image.pick(at.0, at.1) == Some(shown))
            .filter_map(|at| click(m, scene, cam, look, at))
            .collect()
    }

    #[test]
    fn a_window_is_taken_everywhere_it_shows_though_its_walls_opening_stands_in_front_of_it() {
        let mut s = Session::new();
        let wall = id(&s.execute("wall", &json!({"points": [[0, 0], [5000, 0]]})).unwrap()["ids"][0]);
        let window = id(&s.execute("window", &json!({"at": [2500, 0]})).unwrap()["id"]);
        let scene = Scene::new(&s.model);
        let cam = Camera { scale: 0.1, target: [2500., 0., 1600.], ..north() };
        let look = Look::of_3d(&s.model);
        let (x, y, _) = cam.project([2500., 0., 1600.]);
        let taken = taken_along(&s.model, &scene, &cam, &look, y, (x - 100., x + 100.), window);
        assert!(taken.len() > 60, "the window shows across the row: {}", taken.len());
        assert!(taken.iter().all(|id| *id == window), "beside its opening's rim too: {taken:?}, the wall {wall}");

        // A wall that is not its host, standing in front of half of it: its end is taken from beside it, over the window.
        let front = id(&s.execute("wall", &json!({"points": [[0, -1500], [2500, -1500]]})).unwrap()["ids"][0]);
        let scene = Scene::new(&s.model);
        let look = Look::of_3d(&s.model);
        let taken = taken_along(&s.model, &scene, &cam, &look, y, (x, x + 20.), window);
        assert_eq!(taken.first(), Some(&front), "{taken:?}");
        assert_eq!(taken.last(), Some(&window), "{taken:?}");
    }

    /// A component whose family is one model line, 2 m up from its point at `at`.
    fn upright_line(s: &mut Session, at: [f64; 2]) -> Id {
        let line = json!({"start": [0, 0, 0], "end": [0, 0, 2000], "host": {"plane": crate::family::CENTER_FRONT_BACK.to_string()}});
        s.execute("family", &json!({"name": "Stroke", "category": "generic", "types": {"A": {}}, "model_lines": [line]})).unwrap();
        id(&s.execute("component", &json!({"family": "Stroke", "at": at})).unwrap()["id"])
    }

    #[test]
    fn a_model_line_on_a_face_seen_aslant_is_picked_as_far_on_either_side() {
        let mut s = Session::new();
        s.execute("type", &json!({"category": "wall", "name": "Plain", "thickness": 200})).unwrap();
        let wall = id(&s.execute("wall", &json!({"points": [[0, 100], [5000, 100]], "type": "Plain"})).unwrap()["ids"][0]);
        let line = upright_line(&mut s, [2500., 0.]);
        let scene = Scene::new(&s.model);
        let look = Look::of_3d(&s.model);
        for azimuth in [-45., -135.] {
            let cam = Camera { azimuth, elevation: 20., scale: 0.1, target: [2500., 0., 1000.], ..north() };
            let (x, y, _) = cam.project([2500., 0., 1000.]);
            for dx in [-4., 4.] {
                assert_eq!(scene.render_in(&cam, &[], &look).pick(x + dx, y), Some(wall));
                assert_eq!(click(&s.model, &scene, &cam, &look, (x + dx, y)), Some(line), "{dx} px beside it from {azimuth}");
            }
            assert_eq!(click(&s.model, &scene, &cam, &look, (x + 10., y)), Some(wall), "beyond the reach from {azimuth}");
        }
    }

    #[test]
    fn a_model_line_on_a_wall_behind_is_not_picked_from_over_what_stands_in_front_of_that_wall() {
        let mut s = Session::new();
        s.execute("type", &json!({"category": "wall", "name": "Plain", "thickness": 200})).unwrap();
        s.execute("wall", &json!({"points": [[0, 100], [5000, 100]], "type": "Plain"})).unwrap();
        let line = upright_line(&mut s, [2500., 0.]);
        let made = s.execute("wall", &json!({"points": [[0, -1500], [2470, -1500]], "type": "Plain"}));
        let front = id(&made.unwrap()["ids"][0]);
        let scene = Scene::new(&s.model);
        let look = Look::of_3d(&s.model);
        let cam = Camera { scale: 0.1, target: [2500., 0., 1000.], ..north() };
        // The front wall's end is 3 px from the line: over the wall the wall, though the line is seen beside it.
        let (x, y, _) = cam.project([2500., 0., 1000.]);
        assert!(scene.pointer_candidates(&cam, (x - 5., y), 6., &look).iter().any(|c| c.owner == line));
        assert_eq!(click(&s.model, &scene, &cam, &look, (x - 5., y)), Some(front));
        assert_eq!(click(&s.model, &scene, &cam, &look, (x + 4., y)), Some(line));
    }

    /// A section's picture as the card gives it back, of a view where nothing but lines shows: the processor's ink, and no
    /// element at any pixel, for the card's lines write their colour alone.
    fn from_card(s: &Session, section: Id, view: View) -> (Image, Image) {
        let work = crate::render::SectionWork::new(&s.model);
        let card = crate::render::section_card_cancellable(&s.model, &work, section, &|| false).unwrap();
        let ours = crate::render::section_picture(&s.model, section, view, &[]).unwrap();
        let (cam, cut) = card.through(&s.model, section, view).unwrap();
        let ids = vec![[0, 0]; (view.width * view.height) as usize];
        let theirs = card.picture((cam, cut), (view.width, view.height), ours.rgba.clone(), &ids);
        (ours, theirs)
    }

    #[test]
    fn a_sections_picture_drawn_on_the_card_picks_the_grid_lines_the_processors_does() {
        let (mut s, _, surface) = tower();
        // From the south, and from the south west at an angle: the card's scene is turned to look along one axis.
        for line in [[[0, -400], [6000, -400]], [[-2500, 600], [2000, -3900]]] {
            let section = id(&s.execute("section", &json!({"start": line[0], "end": line[1], "depth": 9000})).unwrap()["id"]);
            let view = View { width: 400, height: 320, cx: 3000., cy: 4500., scale: 0.03, angle: 0. };
            for view in [view, View { scale: 0.05, cx: 3400., cy: 5000., ..view }] {
                let (ours, theirs) = from_card(&s, section, view);
                let mut found = 0;
                for y in (0..320).step_by(3) {
                    for x in 0..400 {
                        let at = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                        let want = ours.pick_within(at.0, at.1, 4.);
                        assert_eq!(theirs.pick_within(at.0, at.1, 4.), want, "at {at:?}");
                        found += usize::from(want == Some(surface));
                    }
                }
                assert!(found > 1000, "the grid's lines are in the view: {found}");
            }
        }
    }
}
