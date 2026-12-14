//! Framed panels, the two ways one is modelled: lofts between closed polylines through points offset from the placement points,
//! and a loaded profile swept round the panel's border with the glass an extrusion. Each stands square to the surface under
//! each of its points, on a flat face and on a curved one, and repeats across a divided surface; and the profiles a family
//! loads are held to their rules.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::divided::{Grid, PointHost};
use super::frame::{norm, unit};
use super::*;
use crate::engine::Session;
use crate::model::{Element, Id};
use crate::view3d::{add, cross, dot, mul, sub};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn id(v: &Value) -> Id {
    v.as_u64().unwrap_or_else(|| panic!("{v} is no id"))
}

fn near(a: P3, b: P3, tol: f64) {
    assert!(norm(sub(a, b)) < tol, "{a:?} is not {b:?}");
}

fn evaluated(d: &Definition) -> Evaluation {
    d.check().unwrap_or_else(|e| panic!("{e}"));
    let r = d.evaluate(&BTreeMap::new(), &Placement::default());
    assert!(!r.failed(), "{:?}", r.diagnostics);
    r
}

fn form(r: &Evaluation, id: &str) -> Mesh {
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => mesh.clone(),
        other => panic!("`{id}` is no form: {other:?}"),
    }
}

fn frame_of(r: &Evaluation, id: &str) -> Frame {
    match r.values.get(id) {
        Some(Evaluated::Point { frame }) => *frame,
        other => panic!("`{id}` is no point: {other:?}"),
    }
}

/// A circle of `points` points `r` round about (`x`, 0), counter-clockwise, as a profile's loop.
fn circle(x: f64, r: f64, points: u32) -> Value {
    json!(
        (0..points)
            .map(|k| f64::from(k) / f64::from(points) * std::f64::consts::TAU)
            .map(|a| [x + r * a.cos(), r * a.sin()])
            .collect::<Vec<_>>()
    )
}

/// A frame's volume: its members `width` wide and `depth` deep inside a panel `w` by `h`, mitred at its corners.
fn frame_volume(w: f64, h: f64, width: f64, depth: f64) -> f64 {
    depth * (w * h - (w - 2. * width) * (h - 2. * width))
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.), "{a} is not {b}");
}

/// The 60 by 100 profile the sweeps here carry, its middle on the path.
const SQUARE: [[f64; 2]; 4] = [[-30., -50.], [30., -50.], [30., 50.], [-30., 50.]];

/// Each piece's twist, in degrees about the piece, as the solid `swept` with [`SQUARE`] along `path` (round to its first point
/// again when `closed`) has it: the turn that takes the corners of the piece's first end section onto those of its last, each
/// seen along the piece from its own point, square to the piece. Seen so, an end section is the profile turned, whatever its
/// mitre, so every corner turns alike: checked.
fn twists_of(swept: &Mesh, path: &[P3], closed: bool) -> Vec<f64> {
    let (n, corners) = (path.len(), SQUARE.len());
    (0..if closed { n } else { n - 1 })
        .map(|k| {
            let k2 = (k + 1) % n;
            let d = unit(sub(path[k2], path[k])).unwrap();
            let seen = |station: usize, j: usize| {
                let v = sub(swept.vertices[station * corners + j], path[station]);
                sub(v, mul(d, dot(v, d)))
            };
            let (across, along) = (0..corners).fold((0., 0.), |(across, along): (f64, f64), j| {
                let (a, b) = (seen(k, j), seen(k2, j));
                (across + dot(cross(a, b), d), along + dot(a, b))
            });
            let angle = across.atan2(along);
            for j in 0..corners {
                let a = seen(k, j);
                near(add(mul(a, angle.cos()), mul(cross(d, a), angle.sin())), seen(k2, j), 1e-6);
            }
            angle.to_degrees()
        })
        .collect()
}

#[test]
fn a_profile_swept_round_a_panel_is_a_closed_frame_mitred_at_its_corners() {
    let r = evaluated(&frame_panel_sweep());
    let frame = form(&r, "frame");
    assert!(frame.closed);
    // Each member 60 wide and 100 deep, inside the panel's border, meeting its neighbours mitred: the volume a frame of
    // four mitred pieces has.
    close(frame.signed_volume(), frame_volume(1200., 900., 60., 100.));
    for v in &frame.vertices {
        assert!((-1e-6..=1200. + 1e-6).contains(&v[0]) && (-1e-6..=900. + 1e-6).contains(&v[1]), "{v:?} is outside the border");
        assert!(v[2].abs() <= 50. + 1e-6, "{v:?} is out of the frame's depth");
    }
    // The glass inside it, 24 thick through its middle.
    let glass = form(&r, "glass");
    close(glass.signed_volume(), 1100. * 800. * 24.);
    assert!(glass.vertices.iter().all(|v| v[2].abs() <= 12. + 1e-6));
}

#[test]
fn a_frame_of_lofts_between_sections_at_its_corners_meets_mitred() {
    let r = evaluated(&frame_panel_loft());
    let mut total = 0.;
    for i in 1..=4 {
        let member = form(&r, &format!("member{i}"));
        assert!(member.closed, "member {i}");
        total += member.signed_volume();
    }
    close(total, frame_volume(1200., 900., 60., 100.));
    // The bottom member is a trapezoid in plan, its inner edge 60 shorter at each end.
    close(form(&r, "member1").signed_volume(), (1200. + 1080.) / 2. * 60. * 100.);
    let glass = form(&r, "glass");
    assert!(glass.closed);
    close(glass.signed_volume(), 1100. * 800. * 24.);
}

#[test]
fn a_sweep_along_an_open_path_is_capped_and_a_catalogue_section_sweeps_as_it_is_drawn() {
    use super::sweep::sweep;
    let up = [0., 0., 1.];
    // A profile 60 by 100 about the path, along an L 1000 then 800: mitred at its turn, capped at its ends.
    let square = vec![vec![[-30., -50.], [30., -50.], [30., 50.], [-30., 50.]]];
    let l = sweep(&[([0., 0., 0.], up), ([1000., 0., 0.], up), ([1000., 800., 0.], up)], false, &square).unwrap();
    assert!(l.closed);
    close(l.signed_volume(), 60. * 100. * 1800.);
    // IPE 100 from the steel catalogue, loaded by its name: its outline's area along a straight run.
    let ipe: LoadedProfile = serde_json::from_value(json!({"name": "IPE 100", "section": "IPE 100"})).unwrap();
    ipe.check().unwrap();
    let area = crate::geom::area(&ipe.rings[0].iter().map(|q| crate::geom::P2(q[0], q[1])).collect::<Vec<_>>()).abs();
    assert!(area > 500. && area < 1500., "IPE 100's outline is {area} mm²");
    let beam = sweep(&[([0., 0., 0.], up), ([3000., 0., 0.], up)], false, &ipe.rings).unwrap();
    close(beam.signed_volume(), area * 3000.);
    // A profile with a hole goes round a closed path only.
    let tube = vec![vec![[-50., -50.], [50., -50.], [50., 50.], [-50., 50.]], vec![[-40., -40.], [-40., 40.], [40., 40.], [40., -40.]]];
    let ring = [([0., 0., 0.], up), ([2000., 0., 0.], up), ([2000., 2000., 0.], up), ([0., 2000., 0.], up)];
    let hollow = sweep(&ring, true, &tube).unwrap();
    close(hollow.signed_volume(), (100. * 100. - 80. * 80.) * 4. * 2000.);
    assert!(sweep(&ring[..2], false, &tube).is_err());
    // A path that turns back, or one of a single point, is refused.
    assert!(sweep(&[([0., 0., 0.], up), ([1000., 0., 0.], up), ([0., 0., 0.], up)], false, &square).is_err());
    assert!(sweep(&[([0., 0., 0.], up)], false, &square).is_err());
}

#[test]
fn a_sweep_whose_path_runs_along_its_points_z_never_turns_its_profile_over() {
    use super::sweep::sweep;
    let up = [0., 0., 1.];
    // A post up, then a beam across, its points' Z all up: the post runs along it, which says nothing of its up there, so it
    // is carried round the bend from the beam's; a post turned over on the way would be pinched and hold far less.
    let square = vec![vec![[-30., -50.], [30., -50.], [30., 50.], [-30., 50.]]];
    let post = sweep(&[([0., 0., 0.], up), ([0., 0., 1000.], up), ([1000., 0., 1000.], up)], false, &square).unwrap();
    close(post.signed_volume(), 60. * 100. * 2000.);
    // A frame stood up in a vertical plane with its points' Z all up, in its plane: every member's up points into the frame,
    // the jambs' as the sills', so the profile's 100 lies in the plane about the border and its 60 out of it.
    let frame = vec![vec![[0., -50.], [60., -50.], [60., 50.], [0., 50.]]];
    let border = [([0., 0., 0.], up), ([1200., 0., 0.], up), ([1200., 0., 900.], up), ([0., 0., 900.], up)];
    let stood = sweep(&border, true, &frame).unwrap();
    close(stood.signed_volume(), 60. * (1300. * 1000. - 1100. * 800.));
    let side = |lo: f64, hi: f64| stood.vertices.iter().all(|v| (lo - 1e-6..=hi + 1e-6).contains(&v[1]));
    assert!(side(0., 60.) || side(-60., 0.), "the frame stands 60 out of its plane, on one side of it");
}

#[test]
fn a_sweep_round_a_closed_path_turns_its_profile_over_where_it_turns_most_anyway() {
    use super::sweep::sweep;
    // Round this path, every point's Z up, the ups its points give can't all agree with the up carried from the point before,
    // so one piece turns the profile over. Left on the piece back to the first point, it would twist that piece 145 degrees
    // and pinch the solid to 23.08e6 mm³; it goes on the piece into the last point, whose up is furthest from the one carried
    // into it, which twists 135, and the solid holds 24.38e6 (the profile's area times the path's length is 28.97e6).
    let path: [P3; 4] = [[0., 0., 0.], [-1000., 0., 0.], [0., -1000., 0.], [0., -1000., -1000.]];
    let solid = sweep(&path.map(|p| (p, [0., 0., 1.])), true, &[SQUARE.to_vec()]).unwrap();
    let twists = twists_of(&solid, &path, true);
    for (t, want) in twists.iter().zip([9.7356, 0., -135., 35.2644]) {
        assert!((t - want).abs() < 0.001, "{twists:?}");
    }
    let volume = solid.signed_volume();
    assert!((volume - 24.3773e6).abs() < 1e3, "the solid holds {volume} mm³");
    // Each stretch here is one piece and the turn over goes on the one into the last point, so ups carried straight from
    // one point's way to the next give this same solid: the two tests after this one tell them apart.
}

#[test]
fn a_sweep_round_a_closed_path_moves_its_turn_over_onto_a_stretch_of_several_pieces_where_it_costs_least() {
    use super::sweep::sweep;
    // Every point's Z up, round a path out of any plane. At the third point the path runs about 4 degrees off up, so its Z
    // gives no up and the stretch from the second point to the fourth is two pieces. The ups come round an odd number of
    // times, so one stretch turns the profile over: left on the piece back to the first point, it would twist it 160 degrees;
    // it goes on the stretch of two pieces, each taking its share, and every up from the fourth point round is turned over
    // with it, so no piece twists more than a quarter turn. Turning over only the fourth point's up would leave the piece
    // back to the first point twisting 160 degrees; weighing each stretch's cost without its longest piece's share of it
    // would put the turn over on the piece into the fifth point, 123 degrees.
    let path: [P3; 5] = [[-1394., -1461., 771.], [61., 1134., 308.], [1420., 529., 980.], [4., 1076., 1869.], [-1209., 1672., -109.]];
    let solid = sweep(&path.map(|p| (p, [0., 0., 1.])), true, &[SQUARE.to_vec()]).unwrap();
    let twists = twists_of(&solid, &path, true);
    for (t, want) in twists.iter().zip([4.0338, 82.7416, 89.1699, -57.4482, 19.6233]) {
        assert!((t - want).abs() < 0.001, "{twists:?}");
    }
}

#[test]
fn a_sweep_round_a_closed_path_counts_its_stretches_from_the_first_point_that_gives_an_up() {
    use super::sweep::sweep;
    // The first point's Z runs with the path there, so it gives no up: the ups start from the second point, and the stretches,
    // and the points turned over with the turn over, are counted round from it. Every other Z is up. Left on the stretch back
    // to the second point, the turn over would twist that stretch's longer piece 136 degrees; it goes on the piece into the
    // sixth point, which twists 107, and every up from there round to the second point is turned over with it, the first
    // point's included, which it comes to last. Counted from the first point instead, the piece into the fifth point would
    // twist 177 degrees.
    let path: [P3; 6] = [
        [-1315., 1166., -645.],
        [-1160., 1947., -1328.],
        [-933., -1957., -1010.],
        [63., -774., 437.],
        [846., -553., -1970.],
        [1694., 1143., 1617.],
    ];
    let n = path.len();
    let way = |a: P3, b: P3| unit(sub(b, a)).unwrap();
    let along = unit(add(way(path[n - 1], path[0]), way(path[0], path[1]))).unwrap();
    let stations: Vec<(P3, P3)> = path.iter().enumerate().map(|(k, p)| (*p, if k == 0 { along } else { [0., 0., 1.] })).collect();
    let solid = sweep(&stations, true, &[SQUARE.to_vec()]).unwrap();
    let twists = twists_of(&solid, &path, true);
    for (t, want) in twists.iter().zip([1.3905, 44.0065, 67.7753, -2.6504, -106.6092, 4.9897]) {
        assert!((t - want).abs() < 0.001, "{twists:?}");
    }
}

#[test]
fn a_sweep_round_a_closed_path_whose_points_give_no_up_spreads_its_twist_over_every_piece() {
    use super::sweep::{sweep, ups};
    // Eight pieces of a metre round a loop that isn't flat (two out along x, across, back, up, back, across and down), each
    // point's Z the way the path runs there, so that none gives an up: an up carried once round it comes back turned a quarter
    // round about the path. Spread round it, each piece of the solid twists an eighth of that, rather than the piece back to
    // the first point all of it, and every up stays square to the path.
    let points: [P3; 8] = [
        [0., 0., 0.],
        [1000., 0., 0.],
        [2000., 0., 0.],
        [2000., 1000., 0.],
        [1000., 1000., 0.],
        [1000., 1000., 1000.],
        [0., 1000., 1000.],
        [0., 0., 1000.],
    ];
    let n = points.len();
    // The way the path runs at each point, halfway round its turn there, as a sweep takes it.
    let alongs: Vec<P3> = (0..n)
        .map(|k| {
            let (a, b) = (unit(sub(points[k], points[(k + n - 1) % n])).unwrap(), unit(sub(points[(k + 1) % n], points[k])).unwrap());
            unit(add(a, b)).unwrap()
        })
        .collect();
    let stations: Vec<(P3, P3)> = points.iter().copied().zip(alongs.iter().copied()).collect();
    let solid = sweep(&stations, true, &[SQUARE.to_vec()]).unwrap();
    let twists = twists_of(&solid, &points, true);
    let whole: f64 = twists.iter().sum();
    assert!((whole.abs() - 90.).abs() < 0.01, "the path turns its up {whole} degrees once round: {twists:?}");
    for t in &twists {
        assert!((t - whole / 8.).abs() < 0.01, "{twists:?} don't each take an eighth of {whole} degrees");
    }
    for (up, along) in ups(&points, &alongs, &[None; 8], true).iter().zip(&alongs) {
        assert!((norm(*up) - 1.).abs() < 1e-9 && dot(*up, *along).abs() < 1e-9, "{up:?} is no up square to the path");
    }
}

#[test]
fn a_sweep_spreads_the_twist_between_two_points_that_give_an_up_by_how_far_along_each_point_is() {
    use super::sweep::sweep;
    // A straight open path along x, its second point's Z up and its fifth's Y, the others' along the path, so that they give
    // none: the up turns a quarter round between the two, each piece between twisting the share of it that it has of their
    // 4 m (1 m, 2 m and 1 m), and is carried on unturned before the first and after the last.
    let points = [0., 500., 1500., 3500., 4500., 5000.].map(|x| [x, 0., 0.]);
    let mut zs = [[1., 0., 0.]; 6];
    zs[1] = [0., 0., 1.];
    zs[4] = [0., 1., 0.];
    let stations: Vec<(P3, P3)> = points.iter().copied().zip(zs).collect();
    let solid = sweep(&stations, false, &[SQUARE.to_vec()]).unwrap();
    let twists = twists_of(&solid, &points, false);
    for (t, want) in twists.iter().zip([0., -22.5, -45., -22.5, 0.]) {
        assert!((t - want).abs() < 1e-6, "{twists:?}");
    }
    // Each section's y, the profile's 100, along the up there: Z at the second point, Y at the fifth.
    for (k, degrees) in [0., 0., 22.5, 67.5, 90., 90.].into_iter().enumerate() {
        let a = f64::to_radians(degrees);
        near(unit(sub(solid.vertices[4 * k + 3], solid.vertices[4 * k])).unwrap(), [0., a.sin(), a.cos()], 1e-9);
    }
}

#[test]
fn an_open_sweep_carries_its_up_back_by_each_piece_before_the_first_point_that_gives_one() {
    use super::sweep::sweep;
    // Along x, then y, then up z, then back along -x and -y: the first three points' Zs run with the path there and give no
    // up, the last three's are up. Before the fourth point, the first that gives one, the up is only carried, back along each
    // piece as the piece sees its two ends, so no piece twists at all. Carried straight from one point's way to the next's,
    // the second and third pieces would twist 19.5 degrees, one each way.
    let points: [P3; 6] = [[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 0.], [1000., 1000., 1000.], [0., 1000., 1000.], [0., 0., 1000.]];
    let r = std::f64::consts::FRAC_1_SQRT_2;
    let zs: [P3; 6] = [[1., 0., 0.], [r, r, 0.], [0., r, r], [0., 0., 1.], [0., 0., 1.], [0., 0., 1.]];
    let stations: Vec<(P3, P3)> = points.iter().copied().zip(zs).collect();
    let solid = sweep(&stations, false, &[SQUARE.to_vec()]).unwrap();
    let twists = twists_of(&solid, &points, false);
    assert!(twists.iter().all(|t| t.abs() < 1e-6), "{twists:?}");
}

#[test]
fn a_sweep_round_a_closed_path_leaves_its_turn_over_on_a_post_that_shares_it_between_its_pieces() {
    use super::sweep::sweep;
    // Out from the top of a post 2 m high and back to its foot, then up it again in five pieces, every point's Z up: up the
    // post the Zs run with the path and give no up. The ups come round an odd number of times, so one stretch turns the
    // profile over. Left on the post, its 153 degrees are shared between the post's five pieces, 31 each; moved onto the
    // piece into the third point, which twists 61 anyway, it would twist that piece 119 and pinch the solid to 42.0e6 mm³.
    // So no piece twists more than those 61 degrees, and the solid holds about the profile's area times the path's length.
    let path: [P3; 8] = [
        [0., 0., 2000.],
        [-2000., -1000., 1000.],
        [-2000., 0., 2000.],
        [0., 0., 0.],
        [0., 0., 400.],
        [0., 0., 800.],
        [0., 0., 1200.],
        [0., 0., 1600.],
    ];
    let solid = sweep(&path.map(|p| (p, [0., 0., 1.])), true, &[SQUARE.to_vec()]).unwrap();
    let twists = twists_of(&solid, &path, true);
    assert!(twists.iter().all(|t| t.abs() < 62.), "{twists:?}");
    assert!(twists[3..].iter().all(|t| (t - twists[3]).abs() < 1e-6 && t.abs() > 30.), "the post's pieces share it alike: {twists:?}");
    let length: f64 = (0..8).map(|k| norm(sub(path[(k + 1) % 8], path[k]))).sum();
    let (volume, ideal) = (solid.signed_volume(), 60. * 100. * length);
    assert!((volume / ideal - 1.).abs() < 0.03, "the solid holds {volume} mm³, not about {ideal}");
}

#[test]
fn a_sweep_measures_each_pieces_twist_as_its_solid_has_it_where_the_path_turns_out_of_its_plane() {
    use super::sweep::sweep;
    // A closed path that turns out of its plane at every point, every point's Z up and giving an up. Measured as each piece
    // sees its two ends, the ups go round an even number of times, so no piece need turn the profile over, and none does.
    // Carried straight from one point's way to the next's, as if the piece between weren't there, they would seem to go round
    // an odd number of times, and turning them over from the fourth point on would twist two pieces 103 and 120 degrees.
    let closed: [P3; 6] = [
        [-1000., -1000., 1000.],
        [1000., -1000., 2000.],
        [2000., 2000., 1000.],
        [1000., 2000., -1000.],
        [-1000., -1000., -1000.],
        [0., 0., -2000.],
    ];
    let solid = sweep(&closed.map(|p| (p, [0., 0., 1.])), true, &[SQUARE.to_vec()]).unwrap();
    let twists = twists_of(&solid, &closed, true);
    assert!(twists.iter().all(|t| t.abs() < 90.), "{twists:?}");
    // Along an open one, every piece into a point that gives an up twists less than a quarter turn: the piece from the third
    // point to the fourth 37 degrees, where, its ups carried straight from one point's way to the next's, it would seem to
    // twist 69 and twist 143, its middle a tenth of the profile.
    let open: [P3; 6] =
        [[2000., -1000., 1000.], [2000., 0., -2000.], [-2000., 1000., 0.], [1000., 1000., 0.], [-1000., 0., 0.], [1000., -1000., -2000.]];
    let solid = sweep(&open.map(|p| (p, [0., 0., 1.])), false, &[SQUARE.to_vec()]).unwrap();
    let twists = twists_of(&solid, &open, false);
    assert!(twists.iter().all(|t| t.abs() < 90.) && twists[2].abs() < 45., "{twists:?}");
}

#[test]
fn a_sweeps_ups_stay_square_to_the_path_on_pieces_of_no_length_and_where_no_point_gives_one() {
    use super::sweep::ups;
    // Every count of stations from none to five, apart or on top of one another (pieces of no length), open and closed, with
    // ups given at some or at none: each up of unit length and square to the way the path runs there.
    let along = [1., 0., 0.];
    let some = [Some([0., 1., 0.]), None, Some([0., 0., -1.]), None, Some([0., -1., 0.])];
    for count in 0..=5 {
        for apart in [0., 1000.] {
            let points: Vec<P3> = (0..count).map(|k| [apart * k as f64, 0., 0.]).collect();
            for given in [some[..count].to_vec(), vec![None; count]] {
                for closed in [false, true] {
                    let got = ups(&points, &vec![along; count], &given, closed);
                    assert_eq!(got.len(), count);
                    for up in &got {
                        assert!((norm(*up) - 1.).abs() < 1e-9 && dot(*up, along).abs() < 1e-9, "{up:?} of {count} {apart} apart");
                    }
                }
            }
        }
    }
}

#[test]
fn hostile_profiles_are_refused_with_a_reason_never_a_panic() {
    let tri = json!([[0, 0], [100, 0], [0, 100]]);
    let long: Vec<[f64; 2]> = (0..257).map(|k| f64::from(k) / 257. * std::f64::consts::TAU).map(|a| [a.cos(), a.sin()]).collect();
    let refused = [
        json!({"name": "", "rings": [tri]}),
        json!({"name": "x".repeat(129), "rings": [tri]}),
        json!({"name": "none", "rings": []}),
        json!({"name": "two points", "rings": [[[0, 0], [1, 0]]]}),
        json!({"name": "flat", "rings": [[[0, 0], [1, 0], [2, 0]]]}),
        json!({"name": "bow tie", "rings": [[[0, 0], [10, 10], [10, 0], [0, 10]]]}),
        json!({"name": "far", "rings": [[[0, 0], [1.0e7, 0], [0, 1]]]}),
        json!({"name": "hole on the edge", "rings": [[[0, 0], [100, 0], [100, 100], [0, 100]], [[0, 10], [10, 10], [10, 20]]]}),
        json!({"name": "too many", "rings": vec![tri.clone(); 17]}),
        json!({"name": "too long", "rings": [long]}),
        json!({"name": "too many points", "rings": [circle(0., 1000., 200), circle(-500., 100., 200), circle(500., 100., 200)]}),
        // Apart, but a loop outside the outline, or an island in a hole, would be swept inside out.
        json!({"name": "beside", "rings": [[[-50, -50], [50, -50], [50, 50], [-50, 50]], [[100, -20], [140, -20], [140, 20], [100, 20]]]}),
        json!({"name": "island", "rings": [circle(0., 100., 24), circle(0., 80., 24), circle(0., 40., 24)]}),
    ];
    for p in refused {
        let refused = serde_json::from_value::<LoadedProfile>(p.clone()).map_err(|e| e.to_string()).and_then(|q| q.check());
        assert!(refused.is_err(), "{p}");
    }
    let unread = [
        json!({"name": "no section", "section": "IPE 9999"}),
        json!({"name": "neither"}),
        json!({"name": "both", "rings": [tri], "section": "IPE 100"}),
        json!({"name": "colour", "rings": [tri], "colour": 1}),
        json!({"name": "nan", "rings": [[["a", 0], [1, 0], [0, 1]]]}),
    ];
    for p in unread {
        assert!(serde_json::from_value::<LoadedProfile>(p.clone()).is_err(), "{p}");
    }
    let nan = LoadedProfile { name: "nan".into(), rings: vec![vec![[f64::NAN, 0.], [1., 0.], [0., 1.]]] };
    assert!(nan.check().is_err());
    // A family's sweep carries a profile it has loaded, of a name it has once, of at most 32.
    let mut d = frame_panel_sweep();
    d.profiles.clear();
    assert!(d.check().unwrap_err().contains("isn't loaded"));
    let mut d = frame_panel_sweep();
    d.profiles.push(frame_profile());
    assert!(d.check().is_err(), "two profiles of one name");
    let mut d = frame_panel_sweep();
    d.profiles.extend((0..32).map(|k| LoadedProfile { name: format!("extra {k}"), ..frame_profile() }));
    assert!(d.check().is_err(), "33 profiles");
    // A hole inside the outline is one.
    let tube = json!({"name": "tube", "rings": [circle(0., 100., 24), circle(0., 80., 24)]});
    serde_json::from_value::<LoadedProfile>(tube).unwrap().check().unwrap();
}

#[test]
fn profiles_load_and_unload_and_a_sweep_is_made_on_a_line() {
    let mut d =
        Definition { nodes: frame_panel_sweep().nodes.into_iter().filter(|n| n.id.starts_with('p')).collect(), ..Definition::default() };
    let border = d.add_chain(&["p1".into(), "p2".into(), "p3".into(), "p4".into()], true).unwrap();
    assert!(d.add_sweep(&border, "Frame 60x100", false).unwrap_err().contains("isn't loaded"));
    d.load_profile(frame_profile()).unwrap();
    let swept = d.add_sweep(&border, "Frame 60x100", false).unwrap();
    assert!(d.add_sweep("p1", "Frame 60x100", false).is_err(), "a point is no path");
    let r = evaluated(&d);
    close(form(&r, &swept).signed_volume(), frame_volume(1200., 900., 60., 100.));
    // Loaded again, a profile of the same name is replaced; while a sweep carries it, it stays.
    d.load_profile(LoadedProfile { rings: vec![vec![[0., -25.], [40., -25.], [40., 25.], [0., 25.]]], ..frame_profile() }).unwrap();
    assert_eq!(d.profiles.len(), 1);
    close(form(&evaluated(&d), &swept).signed_volume(), frame_volume(1200., 900., 40., 50.));
    assert!(d.unload_profile("Frame 60x100").is_err());
    d.remove(&[swept]);
    d.unload_profile("Frame 60x100").unwrap();
    assert!(d.profiles.is_empty());
    assert!(d.load_profile(LoadedProfile { name: "bad".into(), rings: vec![vec![[0., 0.], [1., 0.]]] }).is_err());
}

/// A project with family `name` of definition `d`, and the 6 m by 4 m tower 9 m high, its south face divided a metre each way.
fn tower_with(name: &str, d: &Definition) -> (Session, Id) {
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": name, "types": {"A": {}}, "adaptive": d}));
    let mass = id(&run(&mut s, "mass", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "height": 9000}))["id"]);
    let south = id(&run(&mut s, "divide_surface", json!({"mass": mass, "faces": [0], "u": {"number": 6}, "v": {"number": 9}}))["ids"][0]);
    (s, south)
}

/// Family `family` placed with its points 1, 2, … on `nodes` of `surface`.
fn on_nodes(s: &mut Session, family: &str, surface: Id, nodes: &[(u32, u32)]) -> Id {
    let hosts: serde_json::Map<String, Value> =
        (1..).zip(nodes).map(|(n, (u, v))| (n.to_string(), json!({"on": "node", "surface": surface, "u": u, "v": v}))).collect();
    id(&run(s, "adaptive_place", json!({"family": family, "placements": [{"adaptive": {"hosts": hosts}}]}))["ids"][0])
}

/// The corners of the triangles of component `id`'s form `form`, in the project.
fn corners_of(s: &Session, id: Id, form: &str) -> Vec<P3> {
    let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!("{id} is no component") };
    let r = s.model.component_adaptive_evaluation(c).unwrap();
    assert!(!r.failed(), "{:?}", r.diagnostics);
    let axes = s.model.component_axes(c).unwrap();
    let Some(Evaluated::Form { mesh, .. }) = r.values.get(form) else { panic!("{id} has no form {form}") };
    mesh.vertices.iter().map(|v| axes.point(*v)).collect()
}

#[test]
fn a_swept_frame_on_a_face_stands_square_to_it_in_its_cell_and_repeats() {
    let (mut s, south) = tower_with("Framed", &frame_panel_sweep());
    let first = on_nodes(&mut s, "Framed", south, &[(0, 0), (1, 0), (1, 1), (0, 1)]);
    let made = run(&mut s, "repeat", json!({"id": first}));
    assert_eq!(made["ids"].as_array().map(Vec::len), Some(6 * 9 - 1), "{made}");
    let lookup = s.model.lookup();
    let panels: Vec<Id> = lookup.referrers(&s.model.guid(south)).collect();
    assert_eq!(panels.len(), 6 * 9);
    for p in panels {
        let Some(Element::Component(c)) = s.model.elements.get(p) else { panic!("{p}") };
        let PointHost::Node { u, v, .. } = c.adaptive.as_ref().unwrap().hosts[&1];
        let (x0, z0) = (f64::from(u) * 1000., f64::from(v) * 1000.);
        // The frame inside its cell of the face, 50 out of it and 50 in: square to it.
        for q in corners_of(&s, p, "frame") {
            assert!(q[0] >= x0 - 1e-6 && q[0] <= x0 + 1000. + 1e-6 && q[2] >= z0 - 1e-6 && q[2] <= z0 + 1000. + 1e-6, "{p}: {q:?}");
            assert!(q[1].abs() <= 50. + 1e-6, "{p}: {q:?}");
        }
        // Its glass 50 in from the cell's edges, 12 either side of the face.
        for q in corners_of(&s, p, "glass") {
            assert!(q[0] >= x0 + 50. - 1e-6 && q[0] <= x0 + 950. + 1e-6 && q[1].abs() <= 12. + 1e-6, "{p}: {q:?}");
        }
    }
}

#[test]
fn a_frame_of_lofts_on_a_curved_surface_stands_square_to_it_under_each_corner() {
    // Twelve sides of 6 m round, six of them divided as one surface, a node on each edge every 2.25 m up.
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Framed", "types": {"A": {}}, "adaptive": frame_panel_loft()}));
    let r = 6000.;
    let boundary: Vec<[f64; 2]> = (0..12).map(|k| f64::from(k) * 30f64.to_radians()).map(|a| [r * a.cos(), r * a.sin()]).collect();
    let mass = id(&run(&mut s, "mass", json!({"boundary": boundary, "height": 9000}))["id"]);
    let surface = id(&run(
        &mut s,
        "divide_surface",
        json!({"mass": mass, "faces": [0, 1, 2, 3, 4, 5], "as_one": true, "u": {"number": 6}, "v": {"number": 4}}),
    )["ids"][0]);
    let first = on_nodes(&mut s, "Framed", surface, &[(0, 0), (1, 0), (1, 1), (0, 1)]);
    let made = run(&mut s, "repeat", json!({"id": first}));
    assert_eq!(made["ids"].as_array().map(Vec::len), Some(6 * 4 - 1), "{made}");
    let Some(Element::DividedSurface(d)) = s.model.elements.get(surface) else { panic!("a divided surface") };
    let grid = Grid::of(&s.model, d).unwrap();
    let lookup = s.model.lookup();
    for p in lookup.referrers(&s.model.guid(surface)) {
        let Some(Element::Component(c)) = s.model.elements.get(p) else { panic!("{p}") };
        let ev = s.model.component_adaptive_evaluation(c).unwrap();
        assert!(!ev.failed(), "{p}: {:?}", ev.diagnostics);
        let hosts = &c.adaptive.as_ref().unwrap().hosts;
        for corner in 1..=4u32 {
            let PointHost::Node { u, v, .. } = hosts[&corner];
            let node = grid.node(u, v).unwrap();
            // Each corner's section stands along the surface's normal there: its outer points 50 out and 50 in along it.
            let at = frame_of(&ev, &format!("p{corner}")).origin;
            let (top, bottom) = (frame_of(&ev, &format!("o{corner}t")).origin, frame_of(&ev, &format!("o{corner}b")).origin);
            near(sub(top, at), mul(node.z, 50.), 1e-6);
            near(sub(bottom, at), mul(node.z, -50.), 1e-6);
            // And its inner points in from the corner along the surface, square to the normal.
            let inner = frame_of(&ev, &format!("n{corner}t")).origin;
            assert!((dot(sub(inner, top), node.z)).abs() < 1e-6, "{p}: corner {corner} leans off the surface");
            close(norm(sub(inner, top)), 60. * 2f64.sqrt());
        }
        for i in 1..=4u32 {
            let Some(Evaluated::Form { mesh, .. }) = ev.values.get(&format!("member{i}")) else { panic!("{p}: member {i}") };
            // About a straight member's: 60 wide, 100 deep, as long as the middle of its mitred ends, but for the surface's turn
            // under its corners; one twisted or turned inside out would hold far less.
            let (a, b) = (frame_of(&ev, &format!("p{i}")).origin, frame_of(&ev, &format!("p{}", i % 4 + 1)).origin);
            let expected = 60. * 100. * (norm(sub(b, a)) - 60.);
            let volume = mesh.signed_volume();
            assert!((volume - expected).abs() < 0.1 * expected, "{p}: member {i} holds {volume} mm³, not about {expected}");
        }
    }
}
