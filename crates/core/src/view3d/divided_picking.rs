//! Divided surfaces under the pointer. A divided surface is drawn only as its grid's lines, on a face of its mass: within
//! reach of the pointer those lines are picked as a model line is ([`Scene::line_at`], and in a section's picture, which
//! leaves masses out, [`Image::pick_within`]); between them, over a cell, Tab offers the surface after what the pixel shows
//! ([`Scene::divided_at`]).
use super::*;
use crate::adaptive::divided::{CATEGORY, Grid};

/// How far, mm, a point of a mass's face may stand off the triangles a divided surface's face is drawn in and still be on it:
/// rounding's worth.
const ON_FACE: f64 = 1.0;

impl Scene {
    /// The divided surfaces of `m`, the model this scene is of, that `look` shows and whose grid covers the face of their mass
    /// at pixel `at`, over a cell or on a line: where the pointer's line of sight meets the mass nearest the camera, whatever
    /// stands in front of it, as Tab lists what lies along the line. What Tab offers over a cell, where no line of the grid
    /// is within reach; nothing in a wireframe, which draws no faces.
    pub fn divided_at(&self, m: &Model, cam: &Camera, at: (f64, f64), look: &Look) -> Vec<Id> {
        if look.style() == VisualStyle::Wireframe || !(at.0.is_finite() && at.1.is_finite()) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for id in m.rare(CATEGORY) {
            let Some(Element::DividedSurface(d)) = m.elements.get(id) else { continue };
            if !look.shows(id) || crate::link::is_linked(id) {
                continue;
            }
            let Some(mass) = m.elements.id(d.mass) else { continue };
            let Some(grid) = Grid::of(m, d) else { continue };
            // The mass's face nearest the camera at the pixel: the triangle there, and the middle of it.
            let hit = self
                .spans
                .iter()
                .filter(|s| s.id == mass)
                .filter_map(|s| self.hit_among(cam, at, look, s.at.clone()))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            let Some(tri) = hit.and_then(|(_, i)| self.tris.get(i)) else { continue };
            let [a, b, c] = tri.p;
            let middle = mul(add(add(a, b), c), 1.0 / 3.0);
            if grid.faces.iter().any(|f| drawn(*f, grid.strips).any(|t| on(middle, &t))) {
                out.push(id);
            }
        }
        out
    }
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

    /// What a click at `at` takes in the processor's picture of `scene`, as the 3D view takes it: a line near it, else what the
    /// pixel shows.
    fn click(scene: &Scene, cam: &Camera, look: &Look, at: (f64, f64)) -> Option<Id> {
        let image = scene.render_in(cam, &[], look);
        let hit = image.pick(at.0, at.1);
        let under = hit.map(|id| (id, scene.surface_in(&image, cam, at).map_or(f64::INFINITY, |s| cam.project(s.at).2)));
        scene.line_at(cam, at, 6., look, under).map(|c| c.owner).or(hit)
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
        assert_eq!(click(&scene, &cam, &look, (x + 3., y)), Some(surface));
        assert_eq!(click(&scene, &cam, &look, (x - 3., y)), Some(surface));
        // A v line too, across the face.
        let (vx, vy, _) = cam.project([4500., 0., 6000.]);
        assert_eq!(click(&scene, &cam, &look, (vx, vy - 4.)), Some(surface));
        // In the middle of a cell, 15 pixels from every line, the mass.
        let (cx, cy, _) = cam.project([4500., 0., 6500.]);
        assert_eq!(click(&scene, &cam, &look, (cx, cy)), Some(mass));
        let near = scene.pointer_candidates(&cam, (x + 3., y), 6., &look);
        assert_eq!(near.first().map(|c| (c.key(), c.kind)), Some(((surface, None), PointerKind::Line)));
        assert!(scene.pointer_candidates(&cam, (cx, cy), 6., &look).iter().all(|c| c.owner != surface));
    }

    #[test]
    fn a_grid_line_is_not_picked_through_a_wall_in_front_of_it() {
        let (mut s, _, surface) = tower();
        let wall = id(&s.execute("wall", &json!({"points": [[0, -1000], [6000, -1000]], "height": 9500})).unwrap()["ids"][0]);
        let scene = Scene::new(&s.model);
        let cam = north();
        let look = Look::of_3d(&s.model);
        let (x, y, _) = cam.project([4000., 0., 6500.]);
        assert_eq!(click(&scene, &cam, &look, (x + 3., y)), Some(wall));
        assert!(scene.pointer_candidates(&cam, (x + 3., y), 6., &look).iter().all(|c| c.owner != surface));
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
        // Over a wall in front of it, the wall.
        let wall = id(&s.execute("wall", &json!({"points": [[0, -250], [6000, -250]], "height": 6600})).unwrap()["ids"][0]);
        let image = crate::render::section_picture(&s.model, section, view, &[]).unwrap();
        let (_, low) = view.px(P2(3000., 6200.));
        assert_eq!(image.pick_within(x + 4., f64::from(low), 6.), Some(wall));
    }
}
