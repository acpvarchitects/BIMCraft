//! Resolve the surface the view picked to a survey host, and place a sketch in its face coordinates.

use bimcraft_core::face::{Chart, FaceId, Surface};
use bimcraft_core::geom::{self, P2};
use bimcraft_core::model::{Element, Id, Model, TOL};
use bimcraft_core::render::{Drawing, Part, Prim};
use bimcraft_core::view3d::{Camera, P3};
use bimcraft_core::walls::shape::Face;

fn plan(p: P3) -> P2 {
    P2(p[0], p[1])
}

fn dot(a: P3, b: P3) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}

fn distance(a: P3, b: P3) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt()
}

pub(crate) fn facing(cam: &Camera, hit: P3, normal: P3) -> bool {
    let toward = cam.toward(hit);
    dot(toward, normal) > 1e-8 * dot(toward, toward).sqrt()
}

fn edge_distance(ring: &[P2], q: P2) -> f64 {
    geom::ring_edges(ring).map(|(a, b)| geom::dist_to_segment(q, a, b)).fold(f64::INFINITY, f64::min)
}

fn in_ring(ring: &[P2], q: P2) -> bool {
    geom::contains(ring, q) || edge_distance(ring, q) <= TOL
}

pub(crate) fn on_face(chart: &Chart, q: P2) -> bool {
    q.is_finite()
        && chart.outline.iter().any(|ring| in_ring(ring, q))
        && chart.openings.iter().all(|ring| !geom::contains(ring, q) || edge_distance(ring, q) <= TOL)
}

fn painted_face(name: &str) -> Option<FaceId> {
    match name {
        "top" => Some(FaceId::Top),
        "bottom" => Some(FaceId::Bottom),
        _ => crate::wall_face_shape::face_named(name).map(|face| match face {
            Face::Exterior => FaceId::Exterior,
            Face::Interior => FaceId::Interior,
        }),
    }
}

/// Section fills cover the projected geometry in the image wherever the view cuts a solid.
pub(crate) fn over_cut(drawing: &Drawing, at: (f32, f32)) -> bool {
    let q = P2(f64::from(at.0), f64::from(at.1));
    drawing.paint_prims().any(|(i, prim)| {
        let Prim::Fill { rings, .. } = prim else { return false };
        if drawing.parts.get(i) != Some(&Part::Cut) {
            return false;
        }
        // Each nested ring switches coverage, just as in Drawing::pick_all.
        rings
            .iter()
            .filter(|ring| {
                let ring: Vec<_> = ring.iter().map(|&(x, y)| P2(f64::from(x), f64::from(y))).collect();
                geom::contains(&ring, q)
            })
            .count()
            % 2
            == 1
    })
}

/// Picking through either kind of drawing returns its support, while normal selection still gets the drawing.
pub(crate) fn support(e: &Element) -> Option<(bimcraft_core::model::Guid, FaceId)> {
    match e {
        Element::SurveyArea(a) => Some((a.host, a.face)),
        Element::FaceLinework(a) => Some((a.host, a.face)),
        _ => None,
    }
}

/// Interpret the nearest visible pick from the 3D or section picture. Check its position even
/// where paint names the face, since a reveal or a cut can belong to the same element.
pub(crate) fn pick(model: &Model, cam: &Camera, px: (f64, f64), id: Id, hit: P3, paint: Option<&str>) -> Option<(Id, FaceId)> {
    let e = model.elements.get(id)?;
    if let Some((guid, face)) = support(e) {
        let host = model.elements.id(guid)?;
        let chart = model.face_chart(guid, face)?;
        return at(&chart, cam, px).map(|_| (host, face));
    }
    let (caps, sides): (&[FaceId], &[P2]) = match e {
        Element::Wall(_) => (&[FaceId::Exterior, FaceId::Interior, FaceId::Top, FaceId::Bottom, FaceId::Start, FaceId::End], &[]),
        Element::Floor(f) => (&[FaceId::Top, FaceId::Bottom], &f.boundary),
        Element::Roof(r) => (&[FaceId::Top, FaceId::Bottom], &r.boundary),
        Element::Ceiling(c) => (&[FaceId::Top, FaceId::Bottom], &c.boundary),
        _ if e.column().is_some() => (&[FaceId::Top, FaceId::Bottom], &[]),
        _ => return None,
    };
    let guid = model.guid(id);
    let column = e.column().map(|_| model.column_outline(e));
    let round = model.column_type(e).is_some_and(|ty| ty.round && ty.profile.is_none());
    let sides = column.as_deref().unwrap_or(sides);
    let score = |face| {
        let chart = model.face_chart(guid, face)?;
        let q = chart.uv(hit);
        if !on_face(&chart, q) || !facing(cam, hit, chart.normal(q)) {
            return None;
        }
        let (gap, tolerance) = match &chart.surface {
            // The column picture uses its 24-sided outline, while the chart uses its true cylinder.
            Surface::Round { .. } => (edge_distance(sides, plan(hit)), TOL),
            // Curved walls are drawn in chords, at most a millimetre off the axis before its thickness is applied.
            Surface::Side { k, chords, .. } => {
                let tolerance = TOL * k.max(1.0);
                let gap = distance(hit, chart.point(q));
                if gap > tolerance && chords.iter().any(|chord| chord.contains(hit, TOL)) { (0.0, TOL) } else { (gap, tolerance) }
            }
            _ => (distance(hit, chart.point(q)), TOL),
        };
        if gap > tolerance || (matches!(face, FaceId::Start | FaceId::End) && !model.faces_of(guid).contains(&face)) {
            return None;
        }
        Some(gap)
    };
    let preferred = paint.and_then(painted_face).filter(|face| caps.contains(face));
    if let Some(face) = preferred.filter(|face| score(*face).is_some()) {
        return Some((id, face));
    }
    let edge_faces = geom::ring_edges(sides)
        .enumerate()
        .filter(|&(_, (a, b))| geom::dist_to_segment(plan(hit), a, b) <= TOL)
        .map(|(i, _)| FaceId::Side(if round { 0 } else { i as u32 }));
    caps.iter()
        .copied()
        .filter(|&face| Some(face) != preferred)
        .chain(edge_faces)
        .filter_map(|face| Some((face, score(face)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(face, _)| (id, face))
}

/// Map the cursor to the already chosen face. Intersect the actual planes or cylinder of its
/// chart, so shaped and curved hosts work with the same sketch points and grips as planar ones.
pub(crate) fn at(chart: &Chart, cam: &Camera, px: (f64, f64)) -> Option<P2> {
    let on = |origin, normal| cam.on(px, origin, normal);
    let at_origin = || on(chart.point(P2::default()), chart.normal(P2::default())).map(|hit| chart.uv(hit));
    let q = match &chart.surface {
        Surface::Plane { .. } => at_origin(),
        Surface::Side { axis, k, chords, .. } => match axis.arc() {
            Some((centre, radius, ..)) => chords
                .iter()
                .find_map(|chord| {
                    // A grazing ray can hit the actual corner without intersecting the nominal cylinder.
                    let a = chord.corner;
                    let n = (chord.next - a).unit().perp();
                    let hit = on([a.0, a.1, chord.bottom], [n.0, n.1, 0.0])?;
                    let q = chart.uv(hit);
                    (chord.contains(hit, 1e-6) && facing(cam, hit, chart.normal(q))).then_some(q)
                })
                .or_else(|| on_cylinder(chart, cam, px, centre, radius * k)),
            None => at_origin(),
        },
        Surface::Round { centre, radius, .. } => on_cylinder(chart, cam, px, *centre, *radius),
        Surface::Plan { pieces, up, .. } => on_pieces(
            chart,
            cam,
            pieces.iter().filter_map(|(ring, plane)| {
                let hit = cam.on_slope(px, *plane)?;
                let out = if *up { 1.0 } else { -1.0 };
                Some((ring.as_slice(), hit, [-out * plane.g.0, -out * plane.g.1, out]))
            }),
        ),
        Surface::FacetedSide { axis, off, z0, out, facets, .. } => {
            let tangent = axis.tangent(0.0);
            let across = tangent.perp() * *out;
            on_pieces(
                chart,
                cam,
                facets.iter().filter_map(|(ring, plane)| {
                    let origin = axis.at(0.0, off + out * plane.z);
                    let n = across - tangent * plane.g.0;
                    let normal = [n.0, n.1, -plane.g.1];
                    Some((ring.as_slice(), on([origin.0, origin.1, *z0], normal)?, normal))
                }),
            )
            .or_else(|| {
                // Past a shaped side's edge, its chart continues the displacement at the boundary.
                // Refine from the wall's nominal side in the continued plane to keep grips usable there.
                let origin = axis.at(0.0, *off);
                let mut hit = on([origin.0, origin.1, *z0], [across.0, across.1, 0.0])?;
                for _ in 0..4 {
                    let q = chart.uv(hit);
                    let point = chart.point(q);
                    if distance(hit, point) <= 1e-6 {
                        return Some(q);
                    }
                    hit = on(point, chart.normal(q))?;
                }
                None
            })
        }
    }?;
    q.is_finite().then_some(q)
}

fn on_pieces<'a>(chart: &Chart, cam: &Camera, hits: impl Iterator<Item = (&'a [P2], P3, P3)> + Clone) -> Option<P2> {
    let candidates = hits.filter_map(|(ring, hit, normal)| {
        let q = chart.uv(hit);
        facing(cam, hit, normal).then_some((ring, q, hit))
    });
    let matches = |q, hit| distance(chart.point(q), hit) <= 1e-6;
    candidates
        .clone()
        .filter(|(ring, q, hit)| in_ring(ring, *q) && matches(*q, *hit))
        .map(|(_, q, hit)| (q, cam.project(hit).2))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(q, _)| q)
        .or_else(|| {
            // A plane extension supplies a point off the boundary when the chart continues that plane there.
            let mut off: Vec<_> = candidates.map(|(ring, q, hit)| (edge_distance(ring, q), q, hit)).collect();
            off.sort_by(|a, b| a.0.total_cmp(&b.0));
            off.into_iter().find_map(|(_, q, hit)| matches(q, hit).then_some(q))
        })
}

fn on_cylinder(chart: &Chart, cam: &Camera, px: (f64, f64), centre: P2, radius: f64) -> Option<P2> {
    let base = cam.unproject(px);
    let along = cam.toward(base).map(|x| -x);
    let xy = plan(along);
    let length2 = xy.dot(xy);
    if length2 < 1e-12 {
        return None;
    }
    let delta = centre - plan(base);
    let middle = delta.dot(xy) / length2;
    let half = ((radius * radius - delta.cross(xy).powi(2) / length2) / length2).sqrt();
    [middle - half, middle + half].into_iter().map(|t| std::array::from_fn(|i| base[i] + along[i] * t)).find_map(|hit| {
        let q = chart.uv(hit);
        (q.is_finite() && cam.project(hit).2.is_finite() && facing(cam, hit, chart.normal(q))).then_some(q)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bimcraft_core::engine::Session;
    use bimcraft_core::render::{self, View};
    use bimcraft_core::view3d::Scene;
    use bimcraft_core::walls::{self, Axis};
    use serde_json::{Value, json};

    fn make(session: &mut Session, command: &str, params: Value) -> Id {
        let result = session.execute(command, &params).unwrap();
        result["id"].as_u64().or_else(|| result["ids"][0].as_u64()).unwrap()
    }

    fn round_trip(chart: &Chart, cam: &Camera, q: P2) {
        let (x, y, _) = cam.project(chart.point(q));
        let back = at(chart, cam, (x, y)).unwrap();
        assert!(q.dist(back) < 1e-6, "{q:?} returned as {back:?}");
    }

    #[test]
    fn survey_face_raster_and_section_keep_the_same_extents_at_high_dpi() {
        let view = View { cx: 3000.0, cy: 1000.0, scale: 0.1, width: 3200, height: 1600, angle: 0.0 };
        let raster = crate::section_worker::raster_view(view, 2.0);
        assert!(raster.width <= bimcraft_core::view3d::MAX_SIDE);
        assert_eq!(raster.width, raster.height * 2);
        assert!((f64::from(raster.width) / raster.scale - f64::from(view.width) / view.scale).abs() < 1e-6);
    }

    #[test]
    fn survey_face_picks_the_front_wall_and_keeps_cuts_off_the_facade() {
        let mut s = Session::new();
        let front = make(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000}));
        make(&mut s, "wall", json!({"points": [[0, -1800], [6000, -1800]], "height": 3000}));
        let elevation = make(&mut s, "section", json!({"start": [7000, 1000], "end": [-1000, 1000]}));
        let section = make(&mut s, "section", json!({"start": [7000, 0], "end": [-1000, 0]}));
        let model = &s.model;
        let view = View { cx: 4000.0, cy: 1500.0, scale: 0.05, width: 400, height: 200, angle: 0.0 };
        let (cam, _) = render::section_camera(model, elevation, view).unwrap();
        let (image, drawing) = render::section_picture_and_over(model, elevation, view, view, &[]);
        let image = image.unwrap();
        let (x, y) = (200.5, 100.5);
        let hit = image.point(&cam, x, y).unwrap();
        assert_eq!(pick(model, &cam, (x, y), image.pick(x, y).unwrap(), hit, image.face(x, y)), Some((front, FaceId::Exterior)));
        assert!(!over_cut(&drawing, (x as f32, y as f32)));
        let (_, drawing) = render::section_picture_and_over(model, section, view, view, &[]);
        assert!(over_cut(&drawing, (x as f32, y as f32)));
        assert_eq!(pick(model, &cam, (x, y), front, [3000.0, 0.0, 1500.0], Some("exterior")), None);

        let chart = model.face_chart(model.guid(front), FaceId::Top).unwrap();
        let cam = Camera { elevation: 70.0, target: chart.point(P2(3000.0, 0.0)), ..cam };
        let scene = Scene::new(model);
        let image = scene.render(&cam, &[]);
        let (x, y, _) = cam.project(chart.point(P2(3000.0, 0.0)));
        let hit = scene.surface_in(&image, &cam, (x, y)).unwrap();
        assert_eq!(pick(model, &cam, (x, y), hit.id, hit.at, image.face(x, y)), Some((front, FaceId::Top)));
    }

    #[test]
    fn survey_face_picks_the_curved_wall_chord_at_a_mitre_and_rejects_a_reveal() {
        let mut s = Session::new();
        let wall = make(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 180, "height": 3000}));
        make(&mut s, "wall", json!({"points": [[0, 0], [3000, 0]], "height": 3000}));
        let door = make(&mut s, "door", json!({"wall": wall, "offset": 1500}));
        let model = &s.model;
        let chart = model.face_chart(model.guid(wall), FaceId::Interior).unwrap();
        let pick_interior = |hit| {
            let normal = chart.normal(chart.uv(hit));
            let eye = std::array::from_fn(|i| hit[i] + normal[i] * 5000.0);
            let cam = Camera::at(eye, hit, 38.0, 800, 600);
            let (x, y, _) = cam.project(hit);
            pick(model, &cam, (x, y), wall, hit, Some("interior"))
        };

        let z = 1500.0;
        let outline = walls::outline_at(model, wall, z);
        // The interior starts at the first corner of the start cap and continues along the closing edge.
        let side = outline[0] * 0.96 + *outline.last().unwrap() * 0.04;
        let hit = [side.0, side.1, z];
        assert!(distance(hit, chart.point(chart.uv(hit))) > 1.05 * TOL);
        assert_eq!(pick_interior(hit), Some((wall, FaceId::Interior)));

        let w = model.wall(wall).unwrap();
        let e = model.elements.get(door).unwrap();
        let Element::Door(opening) = e else { panic!("expected a door") };
        let hole = walls::hole(model, w, e, opening).unwrap();
        let (_, off) = walls::faces(model, w);
        // The reveal is even closer to the cylinder than the joined chord was.
        let reveal = Axis::of(w).at(hole.s0, off + 1.4);
        assert_eq!(pick_interior([reveal.0, reveal.1, (hole.bottom + hole.top) / 2.0]), None);
    }

    #[test]
    fn survey_cursor_projects_a_grazing_hit_on_the_curved_wall_chord() {
        let mut s = Session::new();
        let wall = make(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 180, "height": 3000}));
        make(&mut s, "wall", json!({"points": [[0, 0], [3000, 0]], "height": 3000}));
        let model = &s.model;
        let chart = model.face_chart(model.guid(wall), FaceId::Interior).unwrap();
        let w = model.wall(wall).unwrap();
        let axis = Axis::of(w);
        let centre = axis.centre().unwrap();
        let (_, off) = walls::faces(model, w);
        let outline = walls::outline_at(model, wall, 1500.0);
        let point = outline[0] * 0.96 + *outline.last().unwrap() * 0.04;
        let radial = (point - centre).unit();
        let toward = radial.perp() + radial * 0.02;
        // The chord faces the camera, but its ray passes wholly outside the nominal cylinder.
        assert!((point - centre).cross(toward.unit()).abs() > axis.radius().unwrap() - off + TOL);
        let hit = [point.0, point.1, 1500.0];
        let eye = [point.0 + toward.0 * 5000.0, point.1 + toward.1 * 5000.0, hit[2]];
        let cam = Camera::at(eye, hit, 38.0, 800, 600);
        let (x, y, _) = cam.project(hit);
        assert_eq!(pick(model, &cam, (x, y), wall, hit, Some("interior")), Some((wall, FaceId::Interior)));
        let uv = at(&chart, &cam, (x, y)).expect("the visible chord is available to the sketch");
        assert!(uv.dist(chart.uv(hit)) < 1e-3, "{uv:?} for {hit:?}");
    }

    #[test]
    fn survey_face_picks_the_curved_wall_chord_that_ends_at_a_door_jamb() {
        let mut s = Session::new();
        let wall = make(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 180, "height": 3000}));
        s.execute("type", &json!({"category": "wall", "name": "Wide return", "thickness": 600})).unwrap();
        make(&mut s, "wall", json!({"points": [[0, 0], [3000, 0]], "type": "Wide return", "height": 3000}));
        make(&mut s, "door", json!({"wall": wall, "type": "Single 900 x 2100", "offset": 470}));
        let model = &s.model;
        let w = model.wall(wall).unwrap();
        let axis = Axis::of(w);
        let centre = axis.centre().unwrap();
        let (_, off) = walls::faces(model, w);
        let z = 1500.0;
        let cap = walls::cap_at(model, wall, false, z)[0];
        let jamb = axis.at(20.0, off);
        let point = cap * 0.44 + jamb * 0.56;
        // The door splits the first chord at u = 20. Both the nominal cylinder and the uncut chord miss the hit.
        let regular = axis.points(0.0, axis.length(), off)[1];
        assert!(point.dist(centre) - (axis.radius().unwrap() - off) > 1.05 * TOL);
        assert!(geom::dist_to_segment(point, cap, regular) > TOL);
        let hit = [point.0, point.1, z];
        let eye = point + (point - centre).unit() * 5000.0;
        let cam = Camera::at([eye.0, eye.1, z], hit, 38.0, 800, 600);
        let (x, y, _) = cam.project(hit);
        assert_eq!(pick(model, &cam, (x, y), wall, hit, Some("interior")), Some((wall, FaceId::Interior)));
    }

    #[test]
    fn survey_face_picks_the_floor_top_edge_and_ceiling_from_the_displayed_surface() {
        for (command, face, q) in [
            ("floor", FaceId::Top, P2(2300.0, 1300.0)),
            ("floor", FaceId::Side(0), P2(2000.0, 50.0)),
            ("ceiling", FaceId::Bottom, P2(2700.0, 2400.0)),
        ] {
            let mut s = Session::new();
            let id = make(&mut s, command, json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]]}));
            let chart = s.model.face_chart(s.model.guid(id), face).unwrap();
            let aim = chart.point(q);
            let eye = std::array::from_fn(|i| aim[i] + chart.normal(q)[i] * 5000.0);
            let cam = Camera::at(eye, aim, 38.0, 500, 300);
            let scene = Scene::new(&s.model);
            let image = scene.render(&cam, &[]);
            let (x, y, _) = cam.project(aim);
            let hit = scene.surface_in(&image, &cam, (x, y)).unwrap();
            assert_eq!(pick(&s.model, &cam, (x, y), hit.id, hit.at, image.face(x, y)), Some((id, face)));
            round_trip(&chart, &cam, q);
        }
    }

    #[test]
    fn survey_face_projects_both_roof_slopes_and_the_curve_of_a_column() {
        let mut s = Session::new();
        let roof = make(&mut s, "roof", json!({"boundary": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], "slope": 30, "overhang": 0}));
        let column = make(&mut s, "column", json!({"type": "Round 300", "at": [14000, 0], "height": 2500}));
        let model = &s.model;
        let chart = model.face_chart(model.guid(roof), FaceId::Top).unwrap();
        let cam = Camera::at([8000.0, -7000.0, 17000.0], [4000.0, 3000.0, 3000.0], 38.0, 800, 600);
        for q in [P2(4000.0, 1000.0), P2(4000.0, 5000.0)] {
            round_trip(&chart, &cam, q);
        }

        let chart = model.face_chart(model.guid(column), FaceId::Side(0)).unwrap();
        let q = P2(60.0, 1250.0);
        let target = chart.point(q);
        let eye = std::array::from_fn(|i| target[i] + chart.normal(q)[i] * 5000.0);
        let cam = Camera::at(eye, target, 38.0, 800, 600);
        round_trip(&chart, &cam, q);
        let scene = Scene::new(model);
        let image = scene.render(&cam, &[]);
        let (x, y, _) = cam.project(target);
        let hit = scene.surface_in(&image, &cam, (x, y)).unwrap();
        assert_eq!(pick(model, &cam, (x, y), hit.id, hit.at, image.face(x, y)), Some((column, FaceId::Side(0))));
    }

    #[test]
    fn survey_face_projects_onto_a_displaced_wall_facet() {
        let mut s = Session::new();
        let wall = make(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000}));
        s.execute("add_wall_face_point", &json!({"id": wall, "face": "exterior", "at": [2000, 1500], "z": 80})).unwrap();
        let chart = s.model.face_chart(s.model.guid(wall), FaceId::Exterior).unwrap();
        assert!(matches!(chart.surface, Surface::FacetedSide { .. }));
        let cam = Camera::at([5000.0, 8000.0, 3200.0], [3000.0, 0.0, 1500.0], 38.0, 800, 600);
        for q in [P2(1100.0, 950.0), P2(3400.0, 2000.0)] {
            round_trip(&chart, &cam, q);
        }
    }
}
