//! Face coordinates (`face.rs`): `(u, v)` to a point and back on every kind of face, arc length along a curved wall, the
//! outline and openings of a face in its own coordinates, and an outline measured on the true surface.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::face::{Chart, FaceId};
use crate::geom::P2;
use crate::model::{Guid, Id};
use crate::view3d::P3;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn first(v: &Value) -> Id {
    v["ids"].get(0).or(Some(&v["id"])).and_then(Value::as_u64).unwrap()
}

fn chart(s: &Session, id: Id, face: FaceId) -> Chart {
    let g: Guid = s.model.guid(id);
    s.model.face_chart(g, face).unwrap_or_else(|| panic!("{id} has no {face:?}"))
}

fn near3(a: P3, b: P3, tol: f64) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < tol)
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() < tol
}

/// `(u, v)` to a point and back is where it started, and the point lies on the face's normal side of the element.
fn round_trips(c: &Chart, uvs: &[P2]) {
    for uv in uvs {
        let p = c.point(*uv);
        let back = c.uv(p);
        assert!(near(back.0, uv.0, 1e-6) && near(back.1, uv.1, 1e-6), "{:?}: {uv:?} to {p:?} and back to {back:?}", c.face);
        let n = c.normal(*uv);
        assert!(near((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt(), 1.0, 1e-9), "{n:?}");
    }
}

fn square(u0: f64, v0: f64, side: f64) -> Vec<P2> {
    vec![P2(u0, v0), P2(u0 + side, v0), P2(u0 + side, v0 + side), P2(u0, v0 + side)]
}

fn assert_side_extent(c: &Chart, u0: f64, u1: f64, area: f64) {
    let (lo, hi) = c.outline.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), q| (lo.min(q.0), hi.max(q.0)));
    assert!(near(lo, u0, 1e-6) && near(hi, u1, 1e-6), "{:?}: expected {u0}..{u1}, got {lo}..{hi}", c.face);
    assert!(near(c.area(), area, 1e-3), "{:?}: expected {area}, got {}", c.face, c.area());
}

#[test]
fn a_straight_walls_faces_map_both_ways() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    let ext = chart(&s, w, FaceId::Exterior);
    round_trips(&ext, &[P2(0.0, 0.0), P2(2500.0, 1200.0), P2(6000.0, 3000.0)]);
    // The exterior is to the left of start to end, 100 out of a wall 200 thick; `u` along the wall, `v` up it.
    assert!(near3(ext.point(P2(2000.0, 1200.0)), [2000.0, 100.0, 1200.0], 1e-9), "{:?}", ext.point(P2(2000.0, 1200.0)));
    assert!(near3(ext.normal(P2(0.0, 0.0)), [0.0, 1.0, 0.0], 1e-12));
    let int = chart(&s, w, FaceId::Interior);
    assert!(near3(int.point(P2(2000.0, 1200.0)), [2000.0, -100.0, 1200.0], 1e-9));
    assert!(near3(int.normal(P2(0.0, 0.0)), [0.0, -1.0, 0.0], 1e-12));
    // The side is 6 m by 3 m.
    assert!(near(ext.area(), 18e6, 1e-3), "{}", ext.area());
    // The ends: across the wall from its exterior, up from its base.
    let start = chart(&s, w, FaceId::Start);
    round_trips(&start, &[P2(50.0, 10.0), P2(200.0, 3000.0)]);
    assert!(near3(start.point(P2(0.0, 0.0)), [0.0, 100.0, 0.0], 1e-9) && near3(start.point(P2(200.0, 0.0)), [0.0, -100.0, 0.0], 1e-9));
    assert!(near3(start.normal(P2(0.0, 0.0)), [-1.0, 0.0, 0.0], 1e-12));
    assert!(near(chart(&s, w, FaceId::End).area(), 200.0 * 3000.0, 1e-3));
    let top = chart(&s, w, FaceId::Top);
    round_trips(&top, &[P2(100.0, 50.0)]);
    assert!(near3(top.point(P2(100.0, 50.0)), [100.0, 50.0, 3000.0], 1e-9));
    assert!(near(top.area(), 6000.0 * 200.0, 1e-3));
    // A wall has no numbered sides; a floor has no exterior.
    assert!(s.model.face_chart(s.model.guid(w), FaceId::Side(0)).is_none());
    assert_eq!(s.model.faces_of(s.model.guid(w)).len(), 6);
}

#[test]
fn side_outlines_follow_both_faces_at_a_mitred_corner() {
    let mut s = Session::new();
    let east = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000})));
    let north = first(&run(&mut s, "wall", json!({"points": [[4000, 0], [4000, 5000]], "height": 3000})));
    // The inside of this turn loses 100 mm on each wall and the outside gains 100 mm.
    for (face, end, start, corner) in
        [(FaceId::Exterior, 3900.0, 100.0, [3900.0, 100.0, 0.0]), (FaceId::Interior, 4100.0, -100.0, [4100.0, -100.0, 0.0])]
    {
        let a = chart(&s, east, face);
        let b = chart(&s, north, face);
        assert_side_extent(&a, 0.0, end, end * 3000.0);
        assert_side_extent(&b, start, 5000.0, (5000.0 - start) * 3000.0);
        assert!(near3(a.point(P2(end, 0.0)), corner, 1e-6));
        assert!(near3(b.point(P2(start, 0.0)), corner, 1e-6));
    }

    run(&mut s, "modify", json!({"id": north, "join": false}));
    for face in [FaceId::Exterior, FaceId::Interior] {
        assert_side_extent(&chart(&s, east, face), 0.0, 4000.0, 12e6);
        assert_side_extent(&chart(&s, north, face), 0.0, 5000.0, 15e6);
    }
}

#[test]
fn the_sides_of_a_tee_branch_stop_at_the_through_walls_finish() {
    let mut s = Session::new();
    let main = first(&run(
        &mut s,
        "wall",
        json!({"points": [[-4000, 0], [4000, 0]], "type": "Exterior - 300mm", "location": "interior-finish", "height": 3000}),
    ));
    let main_faces = [FaceId::Exterior, FaceId::Interior].map(|face| chart(&s, main, face));
    let branch = first(&run(&mut s, "wall", json!({"points": [[3000, 4000], [0, 0]], "height": 3000})));
    // Both sides of the angled branch reach y = 300 at the exterior finish, at different stations along the branch.
    for (face, end, x) in [(FaceId::Exterior, 4550.0, 350.0), (FaceId::Interior, 4700.0, 100.0)] {
        let c = chart(&s, branch, face);
        assert_side_extent(&c, 0.0, end, end * 3000.0);
        assert!(near3(c.point(P2(end, 0.0)), [x, 300.0, 0.0], 1e-6));
    }
    for c in main_faces {
        assert_eq!(chart(&s, main, c.face), c);
    }
}

#[test]
fn a_tall_wall_side_steps_where_it_closes_over_a_lower_neighbour() {
    let mut s = Session::new();
    run(&mut s, "wall", json!({"points": [[4000, 0], [0, 0]], "height": 3000}));
    let tall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [0, 4000]], "height": 6000})));
    // The square end above the short wall reaches u = -100 on both sides. Below its top, the inside starts at u = 100.
    let ext = chart(&s, tall, FaceId::Exterior);
    let int = chart(&s, tall, FaceId::Interior);
    assert_side_extent(&ext, -100.0, 4000.0, 4100.0 * 6000.0);
    assert_side_extent(&int, -100.0, 4000.0, (3900.0 + 4100.0) * 3000.0);
    for corner in [P2(100.0, 3000.0), P2(-100.0, 3000.0)] {
        assert!(int.outline.iter().flatten().any(|q| q.dist(corner) < 1e-6), "missing {corner:?} from {:?}", int.outline);
    }
    let m = int.measure(&square(-50.0, 2950.0, 100.0), &[]);
    assert!(near(m.area, 5000.0, 1e-3) && near(m.outside, 5000.0, 1e-3), "{m:?}");
}

#[test]
fn an_upright_walls_side_outlines_follow_its_slanted_neighbour() {
    let mut s = Session::new();
    run(&mut s, "wall", json!({"points": [[4000, 0], [0, 0]], "height": 3000, "slant": -15}));
    let upright = first(&run(&mut s, "wall", json!({"points": [[0, 0], [0, 4000]], "height": 3000})));
    let angle = 15f64.to_radians();
    let half = 100.0 / angle.cos();
    let shift = 3000.0 * angle.tan();
    // The northward wall's two sides start at the slanted wall's plan offsets, which move north as it rises.
    for (face, start) in [(FaceId::Exterior, -half), (FaceId::Interior, half)] {
        let c = chart(&s, upright, face);
        assert_side_extent(&c, start, 4000.0, (4000.0 - start - shift / 2.0) * 3000.0);
        for corner in [P2(start, 0.0), P2(start + shift, 3000.0)] {
            assert!(c.outline.iter().flatten().any(|q| q.dist(corner) < 1e-6), "{face:?}: missing {corner:?} from {:?}", c.outline);
        }
    }
}

#[test]
fn a_curved_walls_side_is_along_its_location_line_and_measures_developed() {
    let mut s = Session::new();
    // Half a circle of radius 2000 about (2000, 0), turning left: its exterior, to the left, is the inside of the curve.
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 180, "height": 3000})));
    let ext = chart(&s, w, FaceId::Exterior);
    let int = chart(&s, w, FaceId::Interior);
    let pi = std::f64::consts::PI;
    let (re, ri) = (1900.0, 2100.0);
    // `u` runs along the location line on both sides, as a door's offset does: the same length.
    for c in [&ext, &int] {
        let len = c.outline[0].iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max);
        assert!(near(len, pi * 2000.0, 1e-6), "{len}");
    }
    // Developed: each side's area is its own arc's length by its height.
    assert!(near(ext.area(), pi * re * 3000.0, 1.0), "{}", ext.area());
    assert!(near(int.area(), pi * ri * 3000.0, 1.0), "{}", int.area());
    for (c, radius) in [(&ext, re), (&int, ri)] {
        let len = pi * 2000.0;
        round_trips(c, &[P2(0.0, 0.0), P2(len / 3.0, 700.0), P2(len, 3000.0)]);
        // Every point of the side is its radius from the centre, and faces along the radius.
        for u in [0.0, len / 4.0, len / 2.0, len] {
            let p = c.point(P2(u, 500.0));
            let r = (p[0] - 2000.0).hypot(p[1]);
            assert!(near(r, radius, 1e-6), "{r}");
            let n = c.normal(P2(u, 500.0));
            let radial = [(p[0] - 2000.0) / r, p[1] / r];
            let along = n[0] * radial[0] + n[1] * radial[1];
            assert!(near(along.abs(), 1.0, 1e-9), "{n:?} at {p:?}");
            // The inside of the curve faces the centre, the outside away from it.
            assert_eq!(along > 0.0, near(r, ri, 1e-6), "{:?} at radius {r}", c.face);
        }
        // `u` starts square to the location line's start; a square in (u, v) measures its developed area.
        let p0 = c.point(P2(0.0, 0.0));
        assert!(near(p0[1], 0.0, 1e-6), "{p0:?}");
        let m = c.measure(&square(len / 2.0 - 500.0, 1000.0, 1000.0), &[]);
        assert!(near(m.area, 1e6 * radius / 2000.0, 1e-3) && m.outside == 0.0, "{m:?}");
    }
}

#[test]
fn a_curved_side_develops_to_its_join_with_the_same_uv_origin() {
    let mut s = Session::new();
    let arc = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 180, "height": 3000})));
    run(&mut s, "wall", json!({"points": [[0, 0], [3000, 0]], "height": 3000}));
    let len = std::f64::consts::PI * 2000.0;
    // The arc leaves the join southward. Its tangent cap corners are (100, -100) and (-100, 100).
    // Their signed angles about (2000, 0) give the stations along the original location line.
    for (face, radius, dy, x0) in [(FaceId::Exterior, 1900.0, 100.0, 100.0), (FaceId::Interior, 2100.0, -100.0, -100.0)] {
        let c = chart(&s, arc, face);
        let start = 2000.0 * f64::atan(dy / radius);
        assert_side_extent(&c, start, len, (len - start) * radius / 2000.0 * 3000.0);
        assert!(near3(c.point(P2(0.0, 500.0)), [x0, 0.0, 500.0], 1e-6));
        round_trips(&c, &[P2(start, 500.0), P2(len, 3000.0)]);
    }
}

#[test]
fn developed_inner_arc_unwraps_the_start_on_the_original_turn() {
    // At 330 degrees the location-line midpoint is more than half a turn along the inner face.
    let chord = 1000.0 * 15.0_f64.to_radians().sin();
    for (arc, face) in [(330, FaceId::Exterior), (-330, FaceId::Interior)] {
        let mut s = Session::new();
        let w = first(&run(&mut s, "wall", json!({"points":[[0,0],[chord,0]],"arc":arc,"height":3000})));
        let original = chart(&s, w, face);
        assert!(near(original.station_scale(), 0.8, 1e-6));
        let developed = original.developed();
        let len = 400.0 * 330.0_f64.to_radians();
        round_trips(&developed, &[P2(0.0, 1200.0), P2(1.0, 1200.0), P2(len / 2.0, 1200.0), P2(len, 1200.0)]);
    }
}

#[test]
fn developed_joined_arc_scales_chord_stations_and_preserves_heights() {
    let mut s = Session::new();
    let arc = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 180, "height": 3000})));
    run(&mut s, "wall", json!({"points": [[0, 0], [3000, 0]], "height": 3000}));
    for face in [FaceId::Exterior, FaceId::Interior] {
        let c = chart(&s, arc, face);
        let k = c.station_scale();
        let cuts = c.chord_cuts();
        assert!(cuts.iter().any(|(axis, value)| axis.0 == 1.0 && value.abs() > 1e-6));
        let developed = c.developed().chord_cuts();
        assert_eq!(cuts.len(), developed.len());
        for (axis, value) in cuts {
            let expected = if axis.0 == 1.0 { value * k } else { value };
            assert!(
                developed.iter().any(|(a, v)| *a == axis && near(*v, expected, 1e-6)),
                "missing {axis:?} cut at {expected} in {developed:?}"
            );
        }
    }
}

#[test]
fn batched_arc_points_and_normals_match_curved_wall_charts() {
    let mut s = Session::new();
    for arc in [95, -75] {
        let wall = first(&run(&mut s, "wall", json!({"points":[[-2000,450],[4000,2850]],"arc":arc,"height":3000,"base_offset":300})));
        for face in [FaceId::Exterior, FaceId::Interior] {
            let c = chart(&s, wall, face);
            for c in [c.clone(), c.developed()] {
                let mut projector = c.projector();
                // Repeated stations at different heights and past one cacheful of distinct stations.
                for (i, station) in [0, -180, 700, 700, 0, 6200, 70, 80, 90, 100, 110, 120, 130, 700, -180].into_iter().enumerate() {
                    let uv = P2(f64::from(station), i as f64 * 106.0 - 20.0);
                    let (p, n) = projector.point_and_normal(uv);
                    assert_eq!(p.map(f64::to_bits), c.point(uv).map(f64::to_bits));
                    assert_eq!(n.map(f64::to_bits), c.normal(uv).map(f64::to_bits));
                    assert_eq!(p.map(f64::to_bits), projector.point(uv).map(f64::to_bits));
                    assert_eq!(n.map(f64::to_bits), projector.normal(uv).map(f64::to_bits));
                }
            }
        }
    }
}

#[test]
fn uniform_lift_preserves_closed_and_open_sample_positions() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points":[[0,0],[4000,0]],"arc":-90,"height":3000})));
    let c = chart(&s, w, FaceId::Exterior).developed();
    let path = [P2(-40.0, 100.0), P2(1200.0, 1300.0), P2(1200.0, 1600.0), P2(1800.0, 100.0)];
    for step in [100.0, 0.0, f64::INFINITY, 0.1] {
        let samples = |[a, b]: [P2; 2]| {
            let n = if step > 0.0 { ((a.dist(b) / step).ceil() as usize).clamp(1, 256) } else { 1 };
            (0..n).map(move |i| a + (b - a) * (i as f64 / n as f64))
        };
        let open = path.windows(2).flat_map(|w| samples([w[0], w[1]]));
        let expected = open.clone().chain([path[3]]).map(|q| c.point(q)).collect::<Vec<_>>();
        assert_eq!(c.lift_path(&path, step), expected);
        let expected = open.chain(samples([path[3], path[0]])).map(|q| c.point(q)).collect::<Vec<_>>();
        assert_eq!(c.lift(&path, step), expected);
    }
}

#[test]
fn a_floors_top_and_bottom_are_in_its_own_plan_and_measure_on_the_slope() {
    let mut s = Session::new();
    let f = first(&run(&mut s, "floor", json!({"boundary": [[1000, 1000], [7000, 1000], [7000, 5000], [1000, 5000]], "offset": 500})));
    let top = chart(&s, f, FaceId::Top);
    round_trips(&top, &[P2(0.0, 0.0), P2(1500.0, 2000.0)]);
    // The point in plan, as Place on Face's.
    assert!(near3(top.point(P2(1500.0, 2000.0)), [1500.0, 2000.0, 500.0], 1e-9), "{:?}", top.point(P2(1500.0, 2000.0)));
    assert!(near3(top.normal(P2(0.0, 0.0)), [0.0, 0.0, 1.0], 1e-12));
    let bottom = chart(&s, f, FaceId::Bottom);
    assert!(near3(bottom.point(P2(1500.0, 2000.0)), [1500.0, 2000.0, 300.0], 1e-9));
    assert!(near3(bottom.normal(P2(0.0, 0.0)), [0.0, 0.0, -1.0], 1e-12));
    assert!(near(top.area(), 24e6, 1e-3));
    // Its sides: along each edge, up from its bottom, outward.
    let south = chart(&s, f, FaceId::Side(0));
    round_trips(&south, &[P2(100.0, 50.0)]);
    assert!(near3(south.normal(P2(0.0, 0.0)), [0.0, -1.0, 0.0], 1e-12), "{:?}", south.normal(P2(0.0, 0.0)));
    assert!(near(south.area(), 6000.0 * 200.0, 1e-3));
    assert!(s.model.face_chart(s.model.guid(f), FaceId::Side(4)).is_none());
    // Sloped 30°: the top's area is its plan's over the cosine.
    run(&mut s, "modify", json!({"id": f, "slope": 30, "arrow": [[1000, 3000], [7000, 3000]]}));
    let top = chart(&s, f, FaceId::Top);
    round_trips(&top, &[P2(0.0, 0.0), P2(1500.0, 2000.0), P2(6000.0, 4000.0)]);
    let cos = 30f64.to_radians().cos();
    assert!(near(top.area(), 24e6 / cos, 1.0), "{}", top.area());
    let m = top.measure(&square(1000.0, 1000.0, 1000.0), &[]);
    assert!(near(m.area, 1e6 / cos, 1e-3), "{m:?}");
    let n = top.normal(P2(1000.0, 1000.0));
    assert!(near(n[2], cos, 1e-9), "{n:?}");
}

#[test]
fn a_roofs_slopes_are_one_top_measured_slope_by_slope() {
    let mut s = Session::new();
    let r = first(&run(&mut s, "roof", json!({"boundary": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], "slope": 30, "overhang": 0})));
    let top = chart(&s, r, FaceId::Top);
    round_trips(&top, &[P2(1000.0, 1000.0), P2(4000.0, 3000.0), P2(7000.0, 5500.0)]);
    let cos = 30f64.to_radians().cos();
    assert!(near(top.area(), 48e6 / cos, 10.0), "{}", top.area());
    // Each point of it is on the roof's top, which a component on its top would stand on.
    let g = s.model.guid(r);
    for uv in [P2(1000.0, 1000.0), P2(4000.0, 3000.0)] {
        let p = top.point(uv);
        let at = s.model.face_at(g, crate::model::FaceRole::Top, [p[0], p[1]]).unwrap();
        assert!(near3(p, at.point, 1e-6), "{p:?} against {:?}", at.point);
    }
}

#[test]
fn a_columns_faces_square_and_round() {
    let mut s = Session::new();
    run(&mut s, "type", json!({"category": "column", "name": "Pier 400", "width": 400, "depth": 600}));
    let c = first(&run(&mut s, "column", json!({"at": [1000, 1000], "type": "Pier 400", "height": 3000})));
    let side = chart(&s, c, FaceId::Side(0));
    round_trips(&side, &[P2(100.0, 100.0)]);
    assert!(near(side.area(), 400.0 * 3000.0, 1e-3), "{}", side.area());
    assert!(near(chart(&s, c, FaceId::Side(1)).area(), 600.0 * 3000.0, 1e-3));
    assert!(near(chart(&s, c, FaceId::Top).area(), 400.0 * 600.0, 1e-3));
    let round = first(&run(&mut s, "column", json!({"at": [5000, 3000], "type": "Round 300", "height": 2500})));
    let side = chart(&s, round, FaceId::Side(0));
    let tau = std::f64::consts::TAU;
    round_trips(&side, &[P2(0.0, 0.0), P2(400.0, 1000.0), P2(tau * 150.0 - 1.0, 2500.0)]);
    assert!(near(side.area(), tau * 150.0 * 2500.0, 1e-3), "{}", side.area());
    assert!(s.model.face_chart(s.model.guid(round), FaceId::Side(1)).is_none());
}

#[test]
fn a_faces_openings_are_holes_in_its_own_coordinates_and_an_outline_reads_what_they_take() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    run(&mut s, "door", json!({"at": [2000, 0]}));
    let ext = chart(&s, w, FaceId::Exterior);
    assert_eq!(ext.openings.len(), 1);
    let door = &ext.openings[0];
    let (u0, u1) = door.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q.0), b.max(q.0)));
    let (v0, v1) = door.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q.1), b.max(q.1)));
    assert!(u0 < 2000.0 && u1 > 2000.0 && near(v0, 0.0, 1e-9) && v1 > 1500.0, "{door:?}");
    // An outline over all of the door and a metre beyond either jamb: the door takes its own area out.
    let outline = vec![P2(u0 - 1000.0, 0.0), P2(u1 + 1000.0, 0.0), P2(u1 + 1000.0, 2500.0), P2(u0 - 1000.0, 2500.0)];
    let m = ext.measure(&outline, &[]);
    let door_area = (u1 - u0) * (v1 - v0);
    assert!(near(m.area, (u1 - u0 + 2000.0) * 2500.0, 1e-3), "{m:?}");
    assert!(near(m.cut, door_area, 1e-3), "{m:?} against {door_area}");
    assert!(near(m.net(), m.area - door_area, 1e-3));
    // A hole in the outline is left out of both.
    let hole = square(u1 + 100.0, 100.0, 500.0);
    let m2 = ext.measure(&outline, std::slice::from_ref(&hole));
    assert!(near(m2.area, m.area - 250_000.0, 1e-3) && near(m2.cut, m.cut, 1e-3), "{m2:?}");
    // Past the wall's end and over its top: what lies off the face is said, in (u, v).
    let off = ext.measure(&square(5500.0, 2500.0, 1000.0), &[]);
    assert!(near(off.area, 250_000.0, 1e-3) && near(off.outside, 750_000.0, 1e-3), "{off:?}");
}

#[test]
fn a_walls_face_follows_it_moved_lengthened_thickened_and_retyped() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    let uv = P2(2000.0, 1200.0);
    run(&mut s, "move", json!({"ids": [w], "by": [0, 1000]}));
    assert!(near3(chart(&s, w, FaceId::Exterior).point(uv), [2000.0, 1100.0, 1200.0], 1e-9));
    run(&mut s, "modify", json!({"id": w, "end": [9000, 1000]}));
    let ext = chart(&s, w, FaceId::Exterior);
    assert!(near3(ext.point(uv), [2000.0, 1100.0, 1200.0], 1e-9));
    assert!(near(ext.area(), 9000.0 * 3000.0, 1e-3));
    run(&mut s, "type", json!({"category": "wall", "name": "Thick", "thickness": 600}));
    run(&mut s, "modify", json!({"id": w, "type": "Thick"}));
    assert!(near3(chart(&s, w, FaceId::Exterior).point(uv), [2000.0, 1300.0, 1200.0], 1e-9));
    assert!(near3(chart(&s, w, FaceId::Interior).point(uv), [2000.0, 700.0, 1200.0], 1e-9));
}

#[test]
fn a_faces_frame_says_which_way_v_goes_whichever_hand_it_is() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    for (face, normal) in [(FaceId::Exterior, [0.0, 1.0, 0.0]), (FaceId::Interior, [0.0, -1.0, 0.0])] {
        let f = chart(&s, w, face).frame(P2(1000.0, 1000.0));
        assert!(near3(f.x, [1.0, 0.0, 0.0], 1e-9) && near3(f.y, [0.0, 0.0, 1.0], 1e-9) && near3(f.normal, normal, 1e-9), "{f:?}");
    }
    // On the exterior u runs right to left seen from outside: x × y is the inward normal there.
    let f = chart(&s, w, FaceId::Exterior).frame(P2(0.0, 0.0));
    let xy = crate::view3d::cross(f.x, f.y);
    assert!(near3(xy, [0.0, -1.0, 0.0], 1e-9), "{xy:?}");
    let f = chart(&s, w, FaceId::Bottom).frame(P2(100.0, 0.0));
    assert!(near3(f.y, [0.0, 1.0, 0.0], 1e-9) && near3(f.normal, [0.0, 0.0, -1.0], 1e-9), "{f:?}");
}

#[test]
fn a_ceilings_openings_are_counted_once() {
    let mut s = Session::new();
    let hole = json!([[[2000, 1000], [3000, 1000], [3000, 2000], [2000, 2000]]]);
    let c = first(&run(&mut s, "ceiling", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "openings": hole})));
    let under = chart(&s, c, FaceId::Bottom);
    assert!(near(under.area(), 24e6, 1e-3), "{}", under.area());
    let m = under.measure(&[P2(0.0, 0.0), P2(6000.0, 0.0), P2(6000.0, 4000.0), P2(0.0, 4000.0)], &[]);
    assert!(near(m.area, 24e6, 1e-3) && near(m.cut, 1e6, 1e-3) && near(m.net(), 23e6, 1e-3), "{m:?}");
    // A floor's pieces leave its opening out: the same three numbers.
    let f = first(&run(&mut s, "floor", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "openings": hole})));
    let top = chart(&s, f, FaceId::Top);
    let m = top.measure(&[P2(0.0, 0.0), P2(6000.0, 0.0), P2(6000.0, 4000.0), P2(0.0, 4000.0)], &[]);
    assert!(near(m.area, 24e6, 1e-3) && near(m.cut, 1e6, 1e-3) && near(m.outside, 0.0, 1e-3), "{m:?}");
}

#[test]
fn a_shaft_through_a_floor_and_a_void_through_a_wall_are_openings_of_their_faces() {
    let mut s = Session::new();
    let f = first(&run(&mut s, "floor", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "offset": 0})));
    run(
        &mut s,
        "shaft",
        json!({"boundary": [[1000, 1000], [2000, 1000], [2000, 2000], [1000, 2000]], "base_offset": -500, "height": 3000}),
    );
    let m = chart(&s, f, FaceId::Top).measure(&[P2(0.0, 0.0), P2(3000.0, 0.0), P2(3000.0, 3000.0), P2(0.0, 3000.0)], &[]);
    assert!(near(m.area, 9e6, 1e-3) && near(m.cut, 1e6, 1e-3), "{m:?}");
    // A drain whose round void goes through the wall from its exterior.
    run(
        &mut s,
        "family",
        json!({"name": "Drain", "category": "generic", "types": {"A": {}},
               "options": {"work_plane_based": true, "always_vertical": false},
               "forms": [{"void": true, "circle": {"centre": [0, 0], "radius": 150}, "from": -400, "to": 10},
                         {"profile": [[-200, -200], [200, -200], [200, 200], [-200, 200]], "to": 20}]}),
    );
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 8000], [6000, 8000]], "height": 3000})));
    run(&mut s, "component", json!({"family": "Drain", "at": [3000, 8100, 1500], "host": {"face": {"element": w, "face": "exterior"}}}));
    for face in [FaceId::Exterior, FaceId::Interior] {
        let c = chart(&s, w, face);
        assert_eq!(c.openings.len(), 1, "{face:?}: {:?}", c.openings);
        let m = c.measure(&square(2500.0, 1000.0, 1000.0), &[]);
        let disc = std::f64::consts::PI * 150.0 * 150.0;
        assert!(m.cut > disc * 0.97 && m.cut <= disc * 1.0001, "{face:?}: {m:?} against {disc}");
    }
}

#[test]
fn a_walls_top_follows_the_roof_it_is_attached_to_and_measures_on_the_slope() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 3000], [6000, 3000]], "height": 3000})));
    let r = first(&run(
        &mut s,
        "roof",
        json!({"boundary": [[-1000, 0], [7000, 0], [7000, 6000], [-1000, 6000]], "slope": 30, "offset": 4000, "overhang": 0}),
    ));
    run(&mut s, "modify", json!({"id": w, "attach_top": r}));
    let top = chart(&s, w, FaceId::Top);
    // Under the hip roof's ridge along y = 3000 between its hips: the wall's top there is the roof's underside, on the slope.
    let p = top.point(P2(3000.0, 3050.0));
    let under = crate::walls::top_at_offset(&s.model, s.model.wall(w).unwrap(), 3000.0, 50.0);
    assert!(near(p[2], under, 1e-6), "{p:?} against {under}");
    assert!(top.area() > 6000.0 * 200.0 * 1.01, "a sloped top measures more than its plan: {}", top.area());
    // The sides follow it at their own offset: the exterior's top edge is the roof's underside over the exterior.
    let ext = chart(&s, w, FaceId::Exterior);
    let high = ext.outline[0].iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
    assert!(high > 3000.0, "{high}");
}

#[test]
fn an_attached_columns_side_follows_what_it_is_attached_to() {
    let mut s = Session::new();
    run(&mut s, "type", json!({"category": "column", "name": "Pier 400", "width": 400, "depth": 400}));
    let c = first(&run(&mut s, "column", json!({"at": [3000, 1000], "type": "Pier 400", "height": 3000})));
    let r = first(&run(
        &mut s,
        "roof",
        json!({"boundary": [[0, 0], [6000, 0], [6000, 6000], [0, 6000]], "slope": 30, "offset": 4000, "overhang": 0}),
    ));
    let flat = chart(&s, c, FaceId::Side(0)).area();
    run(&mut s, "modify", json!({"id": c, "attach_top": r}));
    let side = chart(&s, c, FaceId::Side(0));
    assert!(side.area() > flat, "{} against {flat}", side.area());
    // Its top lies on the roof's underside, sloped.
    let top = chart(&s, c, FaceId::Top);
    assert!(top.normal(P2(3000.0, 1000.0))[2] < 0.99, "{:?}", top.normal(P2(3000.0, 1000.0)));
}

#[test]
fn an_outline_across_a_roofs_ridge_is_lifted_through_the_ridge() {
    let mut s = Session::new();
    let r = first(&run(&mut s, "roof", json!({"boundary": [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], "slope": 30, "overhang": 0})));
    let top = chart(&s, r, FaceId::Top);
    let ring = square(3500.0, 2500.0, 1000.0);
    let lifted = top.lift(&ring, 100.0);
    let ridge = top.point(P2(3500.0, 3000.0));
    assert!(lifted.iter().any(|p| near3(*p, ridge, 1e-6)), "{lifted:?} misses the ridge {ridge:?}");
    assert!(lifted.iter().all(|p| p[2] <= ridge[2] + 1e-6));
}

#[test]
fn an_outline_round_a_round_column_measures_across_where_u_starts_again() {
    let mut s = Session::new();
    let c = first(&run(&mut s, "column", json!({"at": [5000, 3000], "type": "Round 300", "height": 2500})));
    let side = chart(&s, c, FaceId::Side(0));
    let lap = side.period().unwrap();
    assert!(near(lap, std::f64::consts::TAU * 150.0, 1e-9));
    let across = vec![P2(-200.0, 500.0), P2(200.0, 500.0), P2(200.0, 1500.0), P2(-200.0, 1500.0)];
    let m = side.measure(&across, &[]);
    assert!(near(m.area, 400.0 * 1000.0, 1e-3) && near(m.outside, 0.0, 1e-3), "{m:?}");
    // Its top: a disc, not 24 chords of one.
    let top = chart(&s, c, FaceId::Top);
    let disc = std::f64::consts::PI * 150.0 * 150.0;
    assert!((top.area() - disc).abs() < disc * 1e-4, "{} against {disc}", top.area());
}

#[test]
fn a_walls_end_hidden_by_a_join_is_not_listed() {
    let mut s = Session::new();
    let ids = run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0], [6000, 4000]], "height": 3000}));
    let a = ids["ids"][0].as_u64().unwrap();
    let faces = s.model.faces_of(s.model.guid(a));
    assert!(faces.contains(&FaceId::Start) && !faces.contains(&FaceId::End), "{faces:?}");
}

#[test]
fn a_point_shaped_wall_face_measures_and_lifts_over_its_facets() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    run(&mut s, "add_wall_face_point", json!({"id": w, "face": "exterior", "at": [3000, 1500], "z": 100}));
    let ext = chart(&s, w, FaceId::Exterior);
    let at = P2(3000.0, 600.0);
    assert!(near3(ext.point(at), [3000.0, 140.0, 600.0], 1e-6));
    let n = 1.0 / (1.0_f64 + (1.0_f64 / 15.0).powi(2)).sqrt();
    assert!(near3(ext.normal(at), [0.0, n, -n / 15.0], 1e-8));
    // Two samples less than a millimetre apart sit on opposite sides of the crease from the lower left corner.
    let below = ext.frame(P2(1000.0, 499.9));
    let above = ext.frame(P2(1000.0, 500.1));
    assert!(near3(below.normal, [0.0, n, -n / 15.0], 1e-8));
    assert!(near3(below.x, [1.0, 0.0, 0.0], 1e-8));
    let k = 1.0 / (1.0_f64 + (1.0_f64 / 30.0).powi(2)).sqrt();
    assert!(near3(above.normal, [-k / 30.0, k, 0.0], 1e-8));
    assert!(near3(above.x, [k, k / 30.0, 0.0], 1e-8));
    round_trips(&ext, &[at, P2(3000.0, 1500.0), P2(5900.0, 1700.0)]);
    let area = 9e6 * ((1.0_f64 + (1.0_f64 / 30.0).powi(2)).sqrt() + 1.0 / n);
    assert!(near(ext.area(), area, 1e-4));
    assert!(near(ext.measure(&ext.outline[0], &[]).net(), area, 1e-4));
    let ring = [P2(600.0, 1500.0), P2(5400.0, 1500.0), P2(3000.0, 2400.0)];
    assert!(ext.lift(&ring, 0.0).iter().any(|p| near3(*p, [3000.0, 200.0, 1500.0], 1e-6)));
    assert!(near(chart(&s, w, FaceId::Interior).area(), 18e6, 1e-6));
}

#[test]
fn a_point_shaped_wall_round_trips_its_nominal_width_and_variable_layer_through_ifc() {
    let mut s = Session::new();
    run(
        &mut s,
        "type",
        json!({"category":"wall","name":"Surveyed masonry","layers":[
            {"function":"structure","thickness":200},{"function":"finish","thickness":40,"variable":true}
        ]}),
    );
    let w = first(&run(&mut s, "wall", json!({"points":[[0,0],[4000,0]],"type":"Surveyed masonry","height":3000,"location":"centre"})));
    run(
        &mut s,
        "edit_wall_face_shape",
        json!({"id":w,"face":"exterior","points":[{"at":[0,0],"z":75},{"at":[2000,1500],"z":100}],
        "lines":[{"a":[0,0],"b":[2000,1500]}]}),
    );
    use crate::ifc::{Origin, Schema};
    for schema in [Schema::Ifc4, Schema::Ifc4x3, Schema::Ifc2x3] {
        let file = crate::ifc::export_as(&s.model, Origin::Internal, schema);
        let imported = crate::import::ifc(file.as_bytes(), "shaped wall").unwrap();
        assert!(imported.skipped.is_empty(), "{:?}", imported.skipped);
        let (id, wall) = imported
            .model
            .elements
            .iter()
            .find_map(|(id, e)| match e {
                crate::model::Element::Wall(w) => Some((*id, w)),
                _ => None,
            })
            .unwrap();
        assert!(near(imported.model.thickness(wall), 240.0, 1e-6));
        let layers = imported.model.type_layers("wall", &wall.type_name);
        assert_eq!(layers.iter().map(|l| l.variable).collect::<Vec<_>>(), [false, true]);
        let original = chart(&s, w, FaceId::Exterior);
        let restored = imported.model.face_chart(imported.model.guid(id), FaceId::Exterior).unwrap();
        for at in [P2(0., 0.), P2(2000., 1500.), P2(3100., 2100.)] {
            assert!(near3(restored.point(at), original.point(at), 1e-4));
        }
        assert!(near(restored.area(), original.area(), 1e-4));
    }
}

#[test]
fn a_shaped_walls_caps_measure_the_changes_along_its_perimeter() {
    let mut s = Session::new();
    run(&mut s, "type", json!({"category": "wall", "name": "Caps", "thickness": 200}));
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "type": "Caps", "height": 3000, "location": "centre"})));
    run(
        &mut s,
        "edit_wall_face_shape",
        json!({"id": w, "face": "exterior", "points": [{"at": [0, 1500], "z": 120}, {"at": [6000, 1500], "z": 60},
            {"at": [3000, 3000], "z": 80}]}),
    );
    run(&mut s, "add_wall_face_point", json!({"id": w, "face": "interior", "at": [3000, 0], "z": -40}));
    let top = chart(&s, w, FaceId::Top);
    let bottom = chart(&s, w, FaceId::Bottom);
    let start = chart(&s, w, FaceId::Start);
    let end = chart(&s, w, FaceId::End);
    // Each displaced midpoint adds or removes a triangle from the original rectangle.
    for (cap, expected) in [
        (&top, 6000.0 * (200.0 + 80.0 / 2.0)),
        (&bottom, 6000.0 * (200.0 - 40.0 / 2.0)),
        (&start, 3000.0 * (200.0 + 120.0 / 2.0)),
        (&end, 3000.0 * (200.0 + 60.0 / 2.0)),
    ] {
        assert!(near(cap.area(), expected, 1e-6), "{:?}: {} against {expected}", cap.face, cap.area());
    }
    assert!(near(top.measure(&square(2980.0, 140.0, 20.0), &[]).net(), 400.0, 1e-6));
    assert!(near(bottom.measure(&square(2980.0, -90.0, 20.0), &[]).outside, 400.0, 1e-6));
    assert!(near(start.measure(&square(-80.0, 1490.0, 20.0), &[]).net(), 400.0, 1e-6));
    assert!(near3(start.point(P2(-120.0, 1500.0)), [0.0, 220.0, 1500.0], 1e-6));
}

#[test]
fn a_joined_point_shaped_side_measures_and_clips_survey_geometry_at_its_mitre() {
    use crate::model::Element;
    use crate::walls::shape::{Face, face_triangles};

    for smooth in [false, true] {
        let mut s = Session::new();
        let wall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000})));
        run(&mut s, "wall", json!({"points": [[4000, 0], [4000, 5000]], "height": 3000}));
        run(
            &mut s,
            "edit_wall_face_shape",
            json!({"id": wall, "face": "interior", "smooth": smooth, "points": [
                {"at": [0, 0], "z": -40}, {"at": [4000, 0], "z": -40},
                {"at": [4000, 3000], "z": -40}, {"at": [0, 3000], "z": -40},
                {"at": [2000, 1500], "z": 70}
            ]}),
        );
        let wall_shape = s.model.wall(wall).unwrap();
        let nominal_area: f64 = face_triangles(&s.model, wall_shape, Face::Interior)
            .iter()
            .map(|(ring, plane)| crate::geom::area(ring).abs() * (1.0 + plane.g.dot(plane.g)).sqrt())
            .sum();
        let side = chart(&s, wall, FaceId::Interior);
        // The -40 mm edge displacement puts the side at y = -60 at the mitre x + y = 4000.
        // Its last 60 mm are a flat continuation of the authored side.
        assert_side_extent(&side, 0.0, 4060.0, nominal_area + 60.0 * 3000.0);
        let inside = P2(4040.0, 1500.0);
        assert!(near3(side.point(inside), [4040.0, -60.0, 1500.0], 1e-6), "smooth={smooth}: {:?}", side.point(inside));
        assert!(near3(side.point(P2(4060.0, 1500.0)), [4060.0, -60.0, 1500.0], 1e-6), "smooth={smooth}");
        round_trips(&side, &[inside]);

        let survey =
            first(&run(&mut s, "survey_area", json!({"host": wall, "face": "interior", "outline": square(4030.0, 1450.0, 100.0)})));
        let Some(Element::SurveyArea(area)) = s.model.elements.get(survey) else { panic!("missing survey area {survey}") };
        let resolved = s.model.survey_resolved(area);
        assert!(near(resolved.net, 3000.0, 1e-3) && near(resolved.outside, 7000.0, 1e-3), "smooth={smooth}: {resolved:?}");
        for (triangles, offset) in
            [(crate::survey_area::ifc_patch(area, &side), 0.0), (s.model.survey_decal(area), crate::survey_area::LIFT)]
        {
            let projected_area: f64 = triangles.iter().map(|triangle| crate::geom::area(&triangle.map(|[x, _, z]| P2(x, z))).abs()).sum();
            assert!(near(projected_area, 3000.0, 1e-3), "smooth={smooth}: {projected_area}");
            assert!(triangles.iter().flatten().all(|p| p[0] <= 4060.0 + 1e-6 && near(p[1], -60.0 - offset, 1e-6)));
        }
    }
}

#[test]
fn a_joined_wall_side_follows_its_sloped_attachment_past_the_location_line() {
    let mut s = Session::new();
    let slope = 0.5_f64.atan();
    let floor = first(&run(
        &mut s,
        "floor",
        json!({
            "boundary": [[-1000, -1000], [6000, -1000], [6000, 2000], [-1000, 2000]],
            "offset": 2000.0 + 200.0 / slope.cos(),
            "slope": slope.to_degrees(),
            "arrow": [[0, 0], [5000, 0]]
        }),
    ));
    let wall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "attach_top": floor})));
    run(&mut s, "wall", json!({"points": [[4000, 0], [4000, 3000]], "height": 5000}));

    // The underside is z = 2000 + u/2. The interior mitre reaches u = 4100 at both its foot and its top.
    let side = chart(&s, wall, FaceId::Interior);
    assert_side_extent(&side, 0.0, 4100.0, 4100.0 * (2000.0 + 4050.0) / 2.0);
    let corner = P2(4100.0, 4050.0);
    assert!(side.outline.iter().flatten().any(|q| q.dist(corner) < 1e-6), "{:?}", side.outline);
    let m = side.measure(&square(4070.0, 4010.0, 15.0), &[]);
    assert!(near(m.net(), 225.0, 1e-3) && m.outside < 1e-3, "{m:?}");
}

#[test]
fn a_sloped_attachment_clips_the_horizontal_ledge_between_join_bands() {
    let mut s = Session::new();
    let floor = first(&run(
        &mut s,
        "floor",
        json!({
            "boundary": [[-1000, -1000], [1000, -1000], [1000, 5000], [-1000, 5000]],
            "offset": 2950.0 + 200.0 / 45_f64.to_radians().cos(),
            "slope": 45,
            "arrow": [[0, 0], [0, 4500]]
        }),
    ));
    run(&mut s, "wall", json!({"points": [[4000, 0], [0, 0]], "height": 3000}));
    let tall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [0, 4000]], "attach_top": floor})));

    // The interior starts at u = 100 below the join step. Above it the mitre would reach u = -100, but the
    // underside z = 2950 + u crosses the step at u = 50. The ledge ends there and the rest follows the slope.
    let side = chart(&s, tall, FaceId::Interior);
    assert_side_extent(&side, 50.0, 4000.0, 3900.0 * 3000.0 + 3950.0 * 3950.0 / 2.0);
    for corner in [P2(50.0, 3000.0), P2(100.0, 3000.0)] {
        assert!(side.outline.iter().flatten().any(|q| q.dist(corner) < 1e-6), "missing {corner:?} from {:?}", side.outline);
    }
    let m = side.measure(&square(60.0, 3001.0, 8.0), &[]);
    assert!(near(m.net(), 64.0, 1e-3) && m.outside < 1e-3, "{m:?}");
}

#[test]
fn the_join_of_an_almost_complete_arc_round_trips_past_the_nominal_seam() {
    let mut s = Session::new();
    let angle = 5f64.to_radians();
    let wall = first(&run(
        &mut s,
        "wall",
        json!({
            "points": [[2000, 0], [2000.0 * angle.cos(), -2000.0 * angle.sin()]], "arc": 355, "height": 3000
        }),
    ));
    run(&mut s, "wall", json!({"points": [[2000, 0], [5000, 0]], "height": 3000}));
    let face = chart(&s, wall, FaceId::Exterior);
    let start = -2000.0 * (100.0_f64 / 1900.0).atan();
    assert!(face.outline[0].iter().any(|q| near(q.0, start, 1e-6)), "{:?}", face.outline);
    round_trips(&face, &[P2(start, 1500.0), P2(0.0, 500.0), P2(355f64.to_radians() * 2000.0, 2100.0)]);
}

#[test]
fn a_control_point_beyond_a_shortened_mitre_cannot_fold_the_measured_side_back_over_itself() {
    let mut s = Session::new();
    let wall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000})));
    run(&mut s, "wall", json!({"points": [[4000, 0], [4000, 5000]], "height": 3000}));
    run(
        &mut s,
        "edit_wall_face_shape",
        json!({"id": wall, "face": "interior", "points": [
            {"at":[0,0],"z":-150}, {"at":[4000,0],"z":-150}, {"at":[4000,3000],"z":-150}, {"at":[0,3000],"z":-150},
            {"at":[3980,1500],"z":-150}
        ]}),
    );
    let side = chart(&s, wall, FaceId::Interior);
    assert_side_extent(&side, 0.0, 3950.0, 3950.0 * 3000.0);
    assert!(side.measure(&square(3975.0, 1400.0, 10.0), &[]).area < 1e-6);
    // The part in conflict still follows the original displacement when editing its stored survey.
    assert!(near3(side.point(P2(3980.0, 1500.0)), [3980.0, 50.0, 1500.0], 1e-6));
}
