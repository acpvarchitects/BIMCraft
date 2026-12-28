//! Loft, tested wide (forms campaign, 2026-12-24, a build of ca310c1eb). Revit's Create Form lofts through two or more profiles
//! in the order they were picked: closed ones into a solid, open ones into a surface; each profile any loop of curves, planar
//! or not, made of one curve or of several, whatever their number of points, where each loop starts and which way it runs;
//! through three or more it passes smoothly through the middle ones; one it can't make, it says why. Each test builds a family
//! in code and asserts one of those behaviours (or what `geometry::loft`'s docs promise); one that fails is a finding the fix
//! stage makes pass.

use super::*;

type Values = BTreeMap<String, Val>;

fn none() -> Values {
    BTreeMap::new()
}

/// Reference points at `at`; their ids.
fn points(d: &mut Definition, at: &[P3]) -> Vec<String> {
    at.iter().map(|p| d.add_point(*p)).collect()
}

/// A rectangle `a` by `b` mm centred on `c`, at its height, counter-clockwise seen from above from its south-west corner.
fn rect(c: P3, a: f64, b: f64) -> [P3; 4] {
    [
        [c[0] - a / 2., c[1] - b / 2., c[2]],
        [c[0] + a / 2., c[1] - b / 2., c[2]],
        [c[0] + a / 2., c[1] + b / 2., c[2]],
        [c[0] - a / 2., c[1] + b / 2., c[2]],
    ]
}

/// What a piece of a loop is drawn as.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// A line through two points, or a polyline through more.
    Line,
    /// A spline through its points: straight through two.
    Spline,
}

/// The closed loop through points `ring`, in order, drawn as curves broken at `breaks` (places in `ring`, ascending, the first
/// where the loop starts); curve k drawn as `kinds[k]` (round again when there are fewer). One break: one closed curve.
fn drawn(d: &mut Definition, ring: &[String], breaks: &[usize], kinds: &[Kind]) -> Vec<String> {
    let n = ring.len();
    if let [start] = breaks {
        let ids: Vec<String> = (0..n).map(|i| ring[(start + i) % n].clone()).collect();
        return vec![match kinds[0] {
            Kind::Line => d.add_chain(&ids, true).unwrap(),
            Kind::Spline => d.add_spline(&ids, true).unwrap(),
        }];
    }
    (0..breaks.len())
        .map(|k| {
            let (from, to) = (breaks[k], if k + 1 < breaks.len() { breaks[k + 1] } else { breaks[0] + n });
            let ids: Vec<String> = (from..=to).map(|i| ring[i % n].clone()).collect();
            match kinds[k % kinds.len()] {
                Kind::Line => d.add_chain(&ids, false).unwrap(),
                Kind::Spline => d.add_spline(&ids, false).unwrap(),
            }
        })
        .collect()
}

/// A line from each point of `ring` to the next, round to the first.
fn lines_round(d: &mut Definition, ring: &[String]) -> Vec<String> {
    let breaks: Vec<usize> = (0..ring.len()).collect();
    drawn(d, ring, &breaks, &[Kind::Line])
}

/// A loop of four lines round rectangle `at`, its points made for it.
fn square(d: &mut Definition, at: [P3; 4]) -> Vec<String> {
    let ring = points(d, &at);
    lines_round(d, &ring)
}

/// The loft Create Form makes through `curves` (`add_loft_in` with `values`) and its mesh as the family then evaluates; else
/// why none was made.
fn loft(d: &mut Definition, values: &Values, curves: &[String]) -> Result<Mesh, String> {
    let id = d.add_loft_in(values, Frame::default(), curves, false)?;
    form(d, values, &id)
}

/// Form `id`'s mesh as `d` evaluates with `values`; else what the evaluation says.
fn form(d: &Definition, values: &Values, id: &str) -> Result<Mesh, String> {
    let r = d.evaluate(values, &d.preview);
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => Ok(mesh.clone()),
        _ => Err(format!("`{id}` evaluates to no form: {:?}", r.diagnostics)),
    }
}

/// Whether `mesh` is a closed solid of `want` mm³, within `tolerance` of it (a fraction); else what it is.
fn solid_of(mesh: &Mesh, want: f64, tolerance: f64) -> Result<(), String> {
    if !mesh.closed {
        return Err("the loft through closed loops is no solid".into());
    }
    let got = mesh.signed_volume();
    if (got - want).abs() > tolerance * want.abs() {
        return Err(format!("its volume is {got:.0} mm³, not {want:.0}"));
    }
    Ok(())
}

/// The lowest and the highest of `mesh`'s vertices, each way.
fn bounds(mesh: &Mesh) -> (P3, P3) {
    mesh.vertices.iter().fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(lo, hi), p| {
        ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])])
    })
}

/// The volume of what the family shows, its voids cut.
fn shown_volume(d: &Definition, values: &Values) -> f64 {
    let r = d.evaluate(values, &d.preview);
    assert!(!r.failed(), "{:?}", r.diagnostics);
    r.pieces().iter().flat_map(|p| p.tris.iter()).map(|[a, b, c]| dot(*a, cross(*b, *c)) / 6.).sum::<f64>().abs()
}

/// The widest angle, degrees, between two triangles of a loft's sides that share an edge and face the same way in plan (their
/// normals' plan directions within 30 degrees): how sharply its sides fold up the loft, the turns round a loop left out.
fn sharpest_side_fold(mesh: &Mesh) -> f64 {
    let normal = |f: &[usize; 3]| {
        let [a, b, c] = f.map(|i| mesh.vertices[i]);
        let n = cross(sub(b, a), sub(c, a));
        let l = norm(n);
        n.map(|x| x / l)
    };
    let mut edges: BTreeMap<(usize, usize), Vec<P3>> = BTreeMap::new();
    for f in &mesh.faces {
        let n = normal(f);
        if n[2].abs() > 0.95 {
            continue;
        }
        for i in 0..3 {
            let (a, b) = (f[i], f[(i + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(n);
        }
    }
    let plan = |n: P3| {
        let l = n[0].hypot(n[1]);
        [n[0] / l, n[1] / l]
    };
    edges
        .values()
        .filter(|ns| ns.len() == 2)
        .filter(|ns| {
            let (a, b) = (plan(ns[0]), plan(ns[1]));
            a[0] * b[0] + a[1] * b[1] > 30f64.to_radians().cos()
        })
        .map(|ns| dot(ns[0], ns[1]).clamp(-1., 1.).acos().to_degrees())
        .fold(0., f64::max)
}

/// The area of the polygon `ring` seen from above.
fn plan_area(ring: &[P3]) -> f64 {
    let n = ring.len();
    (0..n).map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1]).sum::<f64>().abs() / 2.
}

/// The volume between two squares `a` and `b` mm wide, one over the other `h` apart, straight from one to the other.
fn frustum(a: f64, b: f64, h: f64) -> f64 {
    h / 3. * (a * a + b * b + a * b)
}

// --- 1. Two, three and five profiles --------------------------------------------------------------------------------------

#[test]
fn two_loops_of_four_lines_loft_into_a_box() {
    let mut d = Definition::default();
    let low = square(&mut d, rect([0., 0., 0.], 1000., 800.));
    let high = square(&mut d, rect([0., 0., 1000.], 1000., 800.));
    let mesh = loft(&mut d, &none(), &[low, high].concat()).unwrap();
    solid_of(&mesh, 1000. * 800. * 1000., 1e-9).unwrap();
}

#[test]
fn three_loops_of_four_lines_one_over_the_other_loft_into_one_box() {
    let mut d = Definition::default();
    let loops: Vec<Vec<String>> = [0., 400., 1000.].iter().map(|z| square(&mut d, rect([0., 0., *z], 1000., 800.))).collect();
    let mesh = loft(&mut d, &none(), &loops.concat()).unwrap();
    solid_of(&mesh, 1000. * 800. * 1000., 1e-9).unwrap();
}

#[test]
fn five_loops_of_changing_size_loft_through_each_of_them() {
    // Squares 1000, 600, 1000, 400 and 800 mm wide, 500 mm apart: the solid passes through each, as wide as it at its height.
    let sides = [1000., 600., 1000., 400., 800.];
    let mut d = Definition::default();
    let loops: Vec<Vec<String>> = sides.iter().enumerate().map(|(k, s)| square(&mut d, rect([0., 0., 500. * k as f64], *s, *s))).collect();
    let mesh = loft(&mut d, &none(), &loops.concat()).unwrap();
    assert!(mesh.closed && mesh.signed_volume() > 0., "a solid");
    let (lo, hi) = bounds(&mesh);
    assert!(lo[2].abs() < 1e-9 && (hi[2] - 2000.).abs() < 1e-9, "{lo:?} {hi:?}");
    for (k, s) in sides.iter().enumerate() {
        let z = 500. * k as f64;
        let at: Vec<&P3> = mesh.vertices.iter().filter(|p| (p[2] - z).abs() < 1e-9).collect();
        let wide = at.iter().fold(0f64, |m, p| m.max(p[0].abs()).max(p[1].abs()));
        assert!((wide - s / 2.).abs() < 1e-9, "at {z} mm the loft is {} wide, its loop {s}", 2. * wide);
    }
}

#[test]
fn two_open_lines_loft_into_a_flat_surface_between_them() {
    let mut d = Definition::default();
    let a = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.]]);
    let b = points(&mut d, &[[0., 0., 700.], [1000., 0., 700.]]);
    let curves = [d.add_chain(&a, false).unwrap(), d.add_chain(&b, false).unwrap()];
    let mesh = loft(&mut d, &none(), &curves).unwrap();
    assert!(!mesh.closed, "open profiles loft into a surface");
    assert!((mesh.area() - 1000. * 700.).abs() < 1e-6, "{}", mesh.area());
}

#[test]
fn three_open_polylines_loft_into_one_wall_through_the_middle_one() {
    let mut d = Definition::default();
    let curves: Vec<String> = [0., 300., 1000.]
        .iter()
        .map(|z| {
            let p = points(&mut d, &[[0., 0., *z], [400., 0., *z], [1000., 0., *z]]);
            d.add_chain(&p, false).unwrap()
        })
        .collect();
    let mesh = loft(&mut d, &none(), &curves).unwrap();
    assert!(!mesh.closed);
    assert!((mesh.area() - 1000. * 1000.).abs() < 1e-6, "{}", mesh.area());
}

#[test]
fn five_open_profiles_of_one_to_five_pieces_loft_into_one_wall() {
    // Profile k is the line from x 0 to 1000, k mm up by 500, drawn as k + 1 pieces of unequal length, lines and two-point
    // splines in turn: every profile is the same straight run, so the loft is the flat wall they stand in.
    let mut d = Definition::default();
    let mut curves = Vec::new();
    for k in 0..5 {
        let z = 500. * k as f64;
        let weights: Vec<f64> = (1..=k + 1).map(|w| w as f64).collect();
        let total: f64 = weights.iter().sum();
        let mut x = 0.;
        let mut at = vec![[0., 0., z]];
        for w in &weights {
            x += 1000. * w / total;
            at.push([x, 0., z]);
        }
        let ids = points(&mut d, &at);
        for (i, pair) in ids.windows(2).enumerate() {
            curves.push(if i % 2 == 0 { d.add_chain(pair, false).unwrap() } else { d.add_spline(pair, false).unwrap() });
        }
    }
    let mesh = loft(&mut d, &none(), &curves).unwrap();
    assert!(!mesh.closed);
    assert!((mesh.area() - 1000. * 2000.).abs() < 1e-3, "{}", mesh.area());
}

// --- 2. Profiles of 1 to 6 curves, lines and splines ----------------------------------------------------------------------

#[test]
fn a_rectangle_of_one_to_four_curves_lofts_into_the_same_box() {
    // Broken at its corners: one closed polyline; two polylines of three points; a line, a polyline and a line; four lines.
    let mut wrong = Vec::new();
    for breaks in [vec![0], vec![0, 2], vec![0, 1, 3], vec![0, 1, 2, 3]] {
        for top in [false, true] {
            let mut d = Definition::default();
            let low = points(&mut d, &rect([0., 0., 0.], 1000., 800.));
            let high = points(&mut d, &rect([0., 0., 1000.], 1000., 800.));
            let (a, b) = if top {
                (lines_round(&mut d, &low), drawn(&mut d, &high, &breaks, &[Kind::Line]))
            } else {
                (drawn(&mut d, &low, &breaks, &[Kind::Line]), lines_round(&mut d, &high))
            };
            let made = loft(&mut d, &none(), &[a, b].concat()).and_then(|m| solid_of(&m, 1000. * 800. * 1000., 1e-6));
            if let Err(e) = made {
                wrong.push(format!("{} loop broken at {breaks:?}: {e}", if top { "top" } else { "bottom" }));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_rectangle_with_points_along_its_sides_lofts_to_a_plain_one_as_a_box() {
    // The bottom loop has a point halfway along its south and its north sides, and is drawn as five or six lines; the top is
    // four lines round the same rectangle. Revit lofts the two into the box they bound.
    let mut wrong = Vec::new();
    for breaks in [vec![0, 1, 2, 3, 4], vec![0, 1, 2, 3, 4, 5]] {
        let mut d = Definition::default();
        let at = [[-500., -400., 0.], [0., -400., 0.], [500., -400., 0.], [500., 400., 0.], [0., 400., 0.], [-500., 400., 0.]];
        let low = points(&mut d, &at);
        let a = drawn(&mut d, &low, &breaks, &[Kind::Line]);
        let b = square(&mut d, rect([0., 0., 1000.], 1000., 800.));
        let made = loft(&mut d, &none(), &[a, b].concat()).and_then(|m| solid_of(&m, 1000. * 800. * 1000., 1e-6));
        if let Err(e) = made {
            wrong.push(format!("{} curves: {e}", breaks.len()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_rectangle_of_lines_and_two_point_splines_lofts_to_one_of_lines_as_a_box() {
    // Two sides of the bottom loop are two-point splines, straight as lines; the top is four lines. The same rectangle twice.
    let mut d = Definition::default();
    let low = points(&mut d, &rect([0., 0., 0.], 1000., 800.));
    let a = drawn(&mut d, &low, &[0, 1, 2, 3], &[Kind::Spline, Kind::Line]);
    let b = square(&mut d, rect([0., 0., 1000.], 1000., 800.));
    let mesh = loft(&mut d, &none(), &[a, b].concat()).unwrap();
    solid_of(&mesh, 1000. * 800. * 1000., 1e-6).unwrap();
}

#[test]
fn loops_of_six_mixed_curves_drawn_alike_loft_into_a_box() {
    // Both loops have a point halfway along each long side and are drawn alike: six curves, lines and two-point splines.
    let mut d = Definition::default();
    let ring = |z: f64| [[-500., -400., z], [0., -400., z], [500., -400., z], [500., 400., z], [0., 400., z], [-500., 400., z]];
    let low = points(&mut d, &ring(0.));
    let high = points(&mut d, &ring(1000.));
    let kinds = [Kind::Line, Kind::Spline, Kind::Line, Kind::Line, Kind::Spline, Kind::Spline];
    let a = drawn(&mut d, &low, &[0, 1, 2, 3, 4, 5], &kinds);
    let b = drawn(&mut d, &high, &[0, 1, 2, 3, 4, 5], &kinds);
    let mesh = loft(&mut d, &none(), &[a, b].concat()).unwrap();
    solid_of(&mesh, 1000. * 800. * 1000., 1e-6).unwrap();
}

#[test]
fn a_triangle_lofts_to_a_square_into_a_solid_between_them() {
    let mut d = Definition::default();
    let tri = points(&mut d, &[[-500., -500., 0.], [500., -500., 0.], [0., 500., 0.]]);
    let a = lines_round(&mut d, &tri);
    let b = square(&mut d, rect([0., 0., 1000.], 1000., 1000.));
    let mesh = loft(&mut d, &none(), &[a, b].concat()).unwrap();
    assert!(mesh.closed, "a solid");
    let (lo, hi) = bounds(&mesh);
    assert!(lo[2].abs() < 1e-9 && (hi[2] - 1000.).abs() < 1e-9 && lo[0] >= -500. - 1e-9 && hi[0] <= 500. + 1e-9, "{lo:?} {hi:?}");
    // Every level cut of it holds at least the triangle's area, as a loft that doesn't twist does.
    assert!(mesh.signed_volume() >= 500_000. * 1000. * 0.99, "{}", mesh.signed_volume());
}

#[test]
fn a_hexagon_of_six_lines_lofts_to_a_square_of_four_without_pinching() {
    // A regular hexagon 1000 mm across its corners under a square 800 mm wide: every level cut between them holds at least the
    // smaller of their areas.
    let mut d = Definition::default();
    let hex: Vec<P3> = (0..6).map(|k| (k as f64 * 60f64).to_radians()).map(|a| [500. * a.cos(), 500. * a.sin(), 0.]).collect();
    let ring = points(&mut d, &hex);
    let a = lines_round(&mut d, &ring);
    let b = square(&mut d, rect([0., 0., 1000.], 800., 800.));
    let mesh = loft(&mut d, &none(), &[a, b].concat()).unwrap();
    assert!(mesh.closed, "a solid");
    let least = plan_area(&hex).min(640_000.);
    assert!(mesh.signed_volume() >= least * 1000. * 0.99, "{} under {}", mesh.signed_volume(), least * 1000.);
}

#[test]
fn a_closed_spline_lofts_to_a_square_of_lines_into_a_solid() {
    // A closed spline through eight points on a circle 500 mm round, under a square 1000 mm wide.
    let mut d = Definition::default();
    let circle: Vec<P3> = (0..8).map(|k| (k as f64 * 45. - 135.).to_radians()).map(|a| [500. * a.cos(), 500. * a.sin(), 0.]).collect();
    let ring = points(&mut d, &circle);
    let a = d.add_spline(&ring, true).unwrap();
    let b = square(&mut d, rect([0., 0., 1000.], 1000., 1000.));
    let mesh = loft(&mut d, &none(), &[vec![a], b].concat()).unwrap();
    assert!(mesh.closed, "a solid");
    let disc = std::f64::consts::PI * 500. * 500.;
    assert!(mesh.signed_volume() >= disc * 1000. * 0.97, "{} under {}", mesh.signed_volume(), disc * 1000.);
}

// --- 3. Where a loop starts, and which way it runs -------------------------------------------------------------------------

#[test]
fn rectangles_that_start_at_different_corners_loft_into_the_same_box() {
    // Each a closed polyline; the top one starts at the next corner round, the opposite one or the one before.
    let mut wrong = Vec::new();
    for start in 1..4 {
        let mut d = Definition::default();
        let low = points(&mut d, &rect([0., 0., 0.], 1000., 800.));
        let high = points(&mut d, &rect([0., 0., 1000.], 1000., 800.));
        let a = d.add_chain(&low, true).unwrap();
        let b = drawn(&mut d, &high, &[start], &[Kind::Line]);
        let made = loft(&mut d, &none(), &[vec![a], b].concat()).and_then(|m| solid_of(&m, 1000. * 800. * 1000., 1e-6));
        if let Err(e) = made {
            wrong.push(format!("top starting at corner {start}: {e}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_rectangle_drawn_clockwise_lofts_to_one_drawn_anticlockwise_into_the_same_box() {
    let mut d = Definition::default();
    let low = points(&mut d, &rect([0., 0., 0.], 1000., 800.));
    let mut high = points(&mut d, &rect([0., 0., 1000.], 1000., 800.));
    high.reverse();
    let a = d.add_chain(&low, true).unwrap();
    let b = d.add_chain(&high, true).unwrap();
    let mesh = loft(&mut d, &none(), &[a, b]).unwrap();
    solid_of(&mesh, 1000. * 800. * 1000., 1e-6).unwrap();
}

#[test]
fn a_loop_of_lines_picked_from_another_line_lofts_into_the_same_box() {
    // Revit takes a closed loop's curves as the loop, whichever is picked first: here the top's third line.
    let mut d = Definition::default();
    let a = square(&mut d, rect([0., 0., 0.], 1000., 800.));
    let b = square(&mut d, rect([0., 0., 1000.], 1000., 800.));
    let picked = [a, vec![b[2].clone(), b[3].clone(), b[0].clone(), b[1].clone()]].concat();
    let mesh = loft(&mut d, &none(), &picked).unwrap();
    solid_of(&mesh, 1000. * 800. * 1000., 1e-6).unwrap();
}

#[test]
fn a_loop_whose_first_picked_line_runs_against_it_lofts_into_the_same_box() {
    // The top loop's lines drawn each from the next corner back: picked first, its first line runs the loop the other way.
    let mut d = Definition::default();
    let a = square(&mut d, rect([0., 0., 0.], 1000., 800.));
    let high = points(&mut d, &rect([0., 0., 1000.], 1000., 800.));
    let b: Vec<String> = (0..4).map(|k| d.add_chain(&[high[(k + 1) % 4].clone(), high[k].clone()], false).unwrap()).collect();
    let mesh = loft(&mut d, &none(), &[a, b].concat()).unwrap();
    solid_of(&mesh, 1000. * 800. * 1000., 1e-6).unwrap();
}

#[test]
fn three_loops_each_started_and_turned_its_own_way_loft_into_one_box() {
    let mut d = Definition::default();
    let p: Vec<Vec<String>> = [0., 500., 1000.].iter().map(|z| points(&mut d, &rect([0., 0., *z], 1000., 800.))).collect();
    let a = drawn(&mut d, &p[0], &[0, 1, 2, 3], &[Kind::Line]);
    let mut middle = p[1].clone();
    middle.reverse();
    let b = drawn(&mut d, &middle, &[1, 3], &[Kind::Line]);
    let c = drawn(&mut d, &p[2], &[2], &[Kind::Line]);
    let mesh = loft(&mut d, &none(), &[a, b, c].concat()).unwrap();
    solid_of(&mesh, 1000. * 800. * 1000., 1e-6).unwrap();
}

// --- 4. Loops that aren't flat ---------------------------------------------------------------------------------------------

#[test]
fn a_saddle_loop_lofts_to_a_flat_square_into_the_solid_under_the_square() {
    // Four lines round a square whose corners rise 0, 200, 0, 200 mm, under a flat square 1000 mm up: the solid between the
    // saddle its corners span and the top, a square metre by 900 mm on average.
    let mut d = Definition::default();
    let at = [[0., 0., 0.], [1000., 0., 200.], [1000., 1000., 0.], [0., 1000., 200.]];
    let a = square(&mut d, at);
    let b = square(&mut d, rect([500., 500., 1000.], 1000., 1000.));
    let mesh = loft(&mut d, &none(), &[a, b].concat()).unwrap();
    solid_of(&mesh, 1e6 * 900., 0.01).unwrap();
}

#[test]
fn two_saddle_loops_one_over_the_other_loft_into_a_solid_their_distance_thick() {
    let mut d = Definition::default();
    let saddle = |z: f64| [[0., 0., z], [1000., 0., z + 200.], [1000., 1000., z], [0., 1000., z + 200.]];
    let a = square(&mut d, saddle(0.));
    let b = square(&mut d, saddle(500.));
    let mesh = loft(&mut d, &none(), &[a, b].concat()).unwrap();
    solid_of(&mesh, 1e6 * 500., 0.01).unwrap();
}

#[test]
fn a_loop_of_eight_points_with_its_sides_bowed_up_lofts_to_a_flat_square() {
    // The top loop has its corners 1000 mm up and a point halfway along each side 1200 mm up: a solid between the two.
    let mut d = Definition::default();
    let low = square(&mut d, rect([500., 500., 0.], 1000., 1000.));
    let at = [
        [0., 0., 1000.],
        [500., 0., 1200.],
        [1000., 0., 1000.],
        [1000., 500., 1200.],
        [1000., 1000., 1000.],
        [500., 1000., 1200.],
        [0., 1000., 1000.],
        [0., 500., 1200.],
    ];
    let ring = points(&mut d, &at);
    let high = lines_round(&mut d, &ring);
    let mesh = loft(&mut d, &none(), &[low, high].concat()).unwrap();
    assert!(mesh.closed, "a solid");
    let v = mesh.signed_volume();
    assert!((1e9..=1.2e9).contains(&v), "{v}");
}

/// An upright strip over the row of points at x 0, 1000 and 2000, bowed `bow` mm north at its middle, from `y` north: a spline
/// along its top `high` mm up, one along its bottom `low` up, and a line down at each end. Its four curves, round from the top.
fn bowed_strip(d: &mut Definition, y: f64, bow: f64, low: f64, high: f64) -> Vec<String> {
    let row = |z: f64| [[0., y, z], [1000., y + bow, z], [2000., y, z]];
    let top = points(d, &row(high));
    let bottom = points(d, &row(low));
    vec![
        d.add_spline(&top, false).unwrap(),
        d.add_chain(&[top[2].clone(), bottom[2].clone()], false).unwrap(),
        d.add_spline(&bottom, false).unwrap(),
        d.add_chain(&[bottom[0].clone(), top[0].clone()], false).unwrap(),
    ]
}

#[test]
fn two_upright_strips_bowed_in_plan_loft_into_a_curved_panel() {
    // Two strips 50 mm high, bowed 200 mm, a metre apart: the panel between them is 50 mm thick over 2000 by 1000 mm in plan.
    let mut d = Definition::default();
    let a = bowed_strip(&mut d, 0., 200., 0., 50.);
    let b = bowed_strip(&mut d, 1000., 200., 0., 50.);
    let mesh = loft(&mut d, &none(), &[a, b].concat()).unwrap_or_else(|e| panic!("Revit lofts the two strips; here: {e}"));
    solid_of(&mesh, 50. * 2000. * 1000., 0.01).unwrap();
}

#[test]
fn upright_strips_bowed_less_than_they_are_high_loft_into_a_curved_panel() {
    // Strips 300 mm high bowed 100 mm stand out of a level plane, so they loft today: kept here to show the line between the two.
    let mut d = Definition::default();
    let a = bowed_strip(&mut d, 0., 100., 0., 300.);
    let b = bowed_strip(&mut d, 1000., 100., 0., 300.);
    let mesh = loft(&mut d, &none(), &[a, b].concat()).unwrap();
    solid_of(&mesh, 300. * 2000. * 1000., 0.01).unwrap();
}

// --- 5. Thin profiles ------------------------------------------------------------------------------------------------------

#[test]
fn level_strips_2_mm_by_2000_mm_loft_into_a_thin_wall() {
    let mut d = Definition::default();
    let a = square(&mut d, rect([0., 0., 0.], 2000., 2.));
    let b = square(&mut d, rect([0., 0., 1000.], 2000., 2.));
    let mesh = loft(&mut d, &none(), &[a, b].concat()).unwrap();
    solid_of(&mesh, 2. * 2000. * 1000., 1e-6).unwrap();
}

#[test]
fn flat_upright_strips_2_mm_high_loft_into_a_thin_plate() {
    let mut d = Definition::default();
    let strip = |y: f64| [[0., y, 0.], [2000., y, 0.], [2000., y, 2.], [0., y, 2.]];
    let a = square(&mut d, strip(0.));
    let b = square(&mut d, strip(1000.));
    let mesh = loft(&mut d, &none(), &[a, b].concat()).unwrap();
    solid_of(&mesh, 2. * 2000. * 1000., 1e-6).unwrap();
}

#[test]
fn upright_strips_2_mm_high_bowed_in_plan_loft_into_a_thin_curved_plate() {
    let mut d = Definition::default();
    let a = bowed_strip(&mut d, 0., 200., 0., 2.);
    let b = bowed_strip(&mut d, 1000., 200., 0., 2.);
    let mesh = loft(&mut d, &none(), &[a, b].concat()).unwrap_or_else(|e| panic!("Revit lofts the two strips; here: {e}"));
    solid_of(&mesh, 2. * 2000. * 1000., 0.01).unwrap();
}

// --- 6. Profiles on points that move with the type ------------------------------------------------------------------------

/// The type's values: lower points `offset` up, upper ones `thickness` over them.
fn values(offset: f64, thickness: f64) -> Values {
    BTreeMap::from([
        ("Offset".to_string(), Val::Number(offset)),
        ("Thickness".to_string(), Val::Number(thickness)),
        ("ThicknessPlusOffset".to_string(), Val::Number(offset + thickness)),
    ])
}

/// A point on point `on`'s XY plane, `up` its Z (a formula of the family's parameters).
fn over(d: &mut Definition, on: &str, up: &str) -> String {
    let id = d.fresh_id("point");
    let transform = Transform { offset: [Expr::Number(0.), Expr::Number(0.), Expr::Formula(up.into())], rotation: Default::default() };
    d.nodes.push(Node {
        id: id.clone(),
        name: "Hosted point".into(),
        operation: Operation::Point { host: Host::Plane { point: on.into(), plane: Plane::Xy }, transform },
        appearance: Appearance::default(),
    });
    id
}

/// Adaptive points at `at`, in order; their ids.
fn adaptive(d: &mut Definition, at: &[P3]) -> Vec<String> {
    let ids = points(d, at);
    for id in &ids {
        d.make_adaptive(id).unwrap();
    }
    ids
}

/// The family `d` with its point `id` dragged to `to`.
fn dragged(d: &mut Definition, v: &Values, id: &str, to: P3) {
    let r = d.evaluate(v, &d.preview);
    d.move_point(id, &r, to).unwrap();
}

/// Four adaptive points round `at`, two points over each (`Offset` and `ThicknessPlusOffset` up), and a loop round the lower
/// ones of four lines and one round the upper ones of four two-point splines, as his other family has: the adaptive points,
/// and the loft between the loops made with type `v`.
fn layered(at: [P3; 4], v: &Values) -> (Definition, Vec<String>, String) {
    let mut d = Definition::default();
    let p = adaptive(&mut d, &at);
    let lo: Vec<String> = p.iter().map(|id| over(&mut d, id, "Offset")).collect();
    let hi: Vec<String> = p.iter().map(|id| over(&mut d, id, "ThicknessPlusOffset")).collect();
    let a = lines_round(&mut d, &lo);
    let b = drawn(&mut d, &hi, &[0, 1, 2, 3], &[Kind::Spline]);
    let id = d.add_loft_in(v, Frame::default(), &[a, b].concat(), false).unwrap();
    (d, p, id)
}

#[test]
fn a_loft_between_loops_on_offset_points_follows_the_types_offsets() {
    let at = rect([500., 400., 0.], 1000., 800.);
    let (d, _, id) = layered(at, &values(10., 15.));
    let mut wrong = Vec::new();
    for (offset, thickness) in [(10., 15.), (100., 400.), (0., 2.), (-50., 25.)] {
        let made = form(&d, &values(offset, thickness), &id).and_then(|m| {
            let (lo, hi) = bounds(&m);
            if (lo[2] - offset).abs() > 1e-6 || (hi[2] - offset - thickness).abs() > 1e-6 {
                return Err(format!("from {} to {} mm up", lo[2], hi[2]));
            }
            solid_of(&m, 1000. * 800. * thickness, 1e-6)
        });
        if let Err(e) = made {
            wrong.push(format!("Offset {offset}, Thickness {thickness}: {e}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_loft_between_loops_on_offset_points_follows_its_adaptive_points_dragged_on_the_level() {
    let v = values(10., 15.);
    let (mut d, p, id) = layered(rect([500., 400., 0.], 1000., 800.), &v);
    let to = [[0., 0., 0.], [1300., -100., 0.], [1100., 900., 0.], [-200., 700., 0.]];
    for (id, at) in p.iter().zip(to) {
        dragged(&mut d, &v, id, at);
    }
    let mesh = form(&d, &v, &id).unwrap();
    solid_of(&mesh, plan_area(&to) * 15., 1e-6).unwrap();
}

#[test]
fn a_loft_between_loops_on_offset_points_follows_its_adaptive_points_moved_up_and_down() {
    // Dragged up and down as well, as his other family's points are: each loop is then warped, the loft as thick all over.
    let v = values(10., 15.);
    let (mut d, p, id) = layered(rect([500., 400., 0.], 1000., 800.), &v);
    let to = [[0., 0., -20.], [1040., 30., 10.], [1000., 820., 60.], [-30., 760., -5.]];
    for (id, at) in p.iter().zip(to) {
        dragged(&mut d, &v, id, at);
    }
    let mesh = form(&d, &v, &id).unwrap();
    solid_of(&mesh, plan_area(&to) * 15., 0.01).unwrap();
    let m2 = form(&d, &values(30., 120.), &id).unwrap();
    solid_of(&m2, plan_area(&to) * 120., 0.01).unwrap();
}

#[test]
fn upright_strips_on_offset_points_still_loft_once_their_row_is_dragged_out_of_line() {
    // Two rows of three adaptive points, a metre apart; over each point two points, `Offset` and `ThicknessPlusOffset` up; a strip
    // round each row. In line, each strip is flat and the loft is made; dragging each row's middle point 200 mm north bows the
    // strips, as his points were dragged, and the loft must still build.
    let v = values(10., 40.);
    let mut d = Definition::default();
    let rows: Vec<Vec<String>> = [0., 1000.].iter().map(|y| adaptive(&mut d, &[[0., *y, 0.], [1000., *y, 0.], [2000., *y, 0.]])).collect();
    let mut curves = Vec::new();
    for row in &rows {
        let lo: Vec<String> = row.iter().map(|id| over(&mut d, id, "Offset")).collect();
        let hi: Vec<String> = row.iter().map(|id| over(&mut d, id, "ThicknessPlusOffset")).collect();
        curves.push(d.add_spline(&hi, false).unwrap());
        curves.push(d.add_spline(&[hi[2].clone(), lo[2].clone()], false).unwrap());
        curves.push(d.add_spline(&lo, false).unwrap());
        curves.push(d.add_spline(&[lo[0].clone(), hi[0].clone()], false).unwrap());
    }
    let id = d.add_loft_in(&v, Frame::default(), &curves, false).unwrap();
    solid_of(&form(&d, &v, &id).unwrap(), 40. * 2000. * 1000., 1e-6).unwrap();
    for (row, y) in rows.iter().zip([0., 1000.]) {
        dragged(&mut d, &v, &row[1], [1000., y + 200., 0.]);
    }
    let mesh = form(&d, &v, &id).unwrap_or_else(|e| panic!("Revit flexes the loft with its points; here: {e}"));
    solid_of(&mesh, 40. * 2000. * 1000., 0.01).unwrap();
}

// --- 7. Profiles in a zigzag -----------------------------------------------------------------------------------------------

#[test]
fn loops_stacked_in_a_zigzag_loft_through_each_in_turn() {
    // Rectangles 500 mm apart up, each 600 mm north of the one before or back: every level cut is the rectangle, so the
    // volume is its area times the height, however the loft runs between them.
    let mut d = Definition::default();
    let loops: Vec<Vec<String>> =
        (0..4).map(|k| square(&mut d, rect([0., if k % 2 == 1 { 600. } else { 0. }, 500. * k as f64], 1000., 800.))).collect();
    let mesh = loft(&mut d, &none(), &loops.concat()).unwrap();
    solid_of(&mesh, 1000. * 800. * 1500., 1e-6).unwrap();
    let (lo, hi) = bounds(&mesh);
    assert!((lo[1] + 400.).abs() < 1e-6 && (hi[1] - 1000.).abs() < 1e-6, "out to the north ones: {lo:?} {hi:?}");
}

#[test]
fn open_profiles_picked_out_of_order_loft_in_the_order_picked() {
    // Lines along x at (y 0, z 0), (y 0, z 1000) and (y 1000, z 500), picked so: the surface runs up the first two and then
    // out to the third, which is its edge, as Revit lofts in the order picked; the second is inside it.
    let mut d = Definition::default();
    let curves: Vec<String> = [[0., 0.], [0., 1000.], [1000., 500.]]
        .iter()
        .map(|[y, z]| {
            let p = points(&mut d, &[[0., *y, *z], [1000., *y, *z]]);
            d.add_chain(&p, false).unwrap()
        })
        .collect();
    let mesh = loft(&mut d, &none(), &curves).unwrap();
    assert!(!mesh.closed);
    let mut uses: BTreeMap<[usize; 2], usize> = BTreeMap::new();
    for [a, b, c] in &mesh.faces {
        for (a, b) in [(*a, *b), (*b, *c), (*c, *a)] {
            *uses.entry([a.min(b), a.max(b)]).or_default() += 1;
        }
    }
    let along = |e: &[usize; 2], y: f64, z: f64| {
        e.iter().all(|i| (mesh.vertices[*i][1] - y).abs() < 1e-6 && (mesh.vertices[*i][2] - z).abs() < 1e-6)
    };
    let border = |y: f64, z: f64| uses.iter().any(|(e, n)| *n == 1 && along(e, y, z));
    assert!(border(0., 0.) && border(1000., 500.), "the first and last picked are its edges");
    assert!(!border(0., 1000.), "the second picked is inside it");
}

#[test]
fn closed_splines_in_a_zigzag_loft_smoothly_through_the_middle_one() {
    // Closed splines through eight points on circles 500 mm round, the middle one 400 mm north of the others.
    let mut d = Definition::default();
    let rings: Vec<String> = [[0., 0.], [400., 500.], [0., 1000.]]
        .iter()
        .map(|[y, z]| {
            let at: Vec<P3> = (0..8).map(|k| (k as f64 * 45.).to_radians()).map(|a| [500. * a.cos(), y + 500. * a.sin(), *z]).collect();
            let ids = points(&mut d, &at);
            d.add_spline(&ids, true).unwrap()
        })
        .collect();
    let mesh = loft(&mut d, &none(), &rings).unwrap();
    assert!(mesh.closed);
    let fold = sharpest_side_fold(&mesh);
    assert!(fold < 15., "it folds {fold:.1}°");
}

// --- 8. Smooth through the middle profiles ---------------------------------------------------------------------------------

/// A circle `r` mm round, `z` up, as eight points: their places.
fn circle(r: f64, z: f64) -> Vec<P3> {
    (0..8).map(|k| (k as f64 * 45.).to_radians()).map(|a| [r * a.cos(), r * a.sin(), z]).collect()
}

#[test]
fn three_closed_splines_loft_smoothly_through_the_middle_one() {
    // Circles 500, 300 and 500 mm round, 500 mm apart: a waist, not two cones meeting at a fold.
    let mut d = Definition::default();
    let rings: Vec<String> = [(500., 0.), (300., 500.), (500., 1000.)]
        .iter()
        .map(|(r, z)| {
            let ids = points(&mut d, &circle(*r, *z));
            d.add_spline(&ids, true).unwrap()
        })
        .collect();
    let mesh = loft(&mut d, &none(), &rings).unwrap();
    let fold = sharpest_side_fold(&mesh);
    assert!(fold < 15., "it folds {fold:.1}°");
}

#[test]
fn three_loops_each_of_four_splines_loft_smoothly_through_the_middle_one() {
    // The same circles, each drawn as four splines of three points (a quarter each), joined into its loop.
    let mut d = Definition::default();
    let mut curves = Vec::new();
    for (r, z) in [(500., 0.), (300., 500.), (500., 1000.)] {
        let ids = points(&mut d, &circle(r, z));
        curves.extend(drawn(&mut d, &ids, &[0, 2, 4, 6], &[Kind::Spline]));
    }
    let mesh = loft(&mut d, &none(), &curves).unwrap();
    let fold = sharpest_side_fold(&mesh);
    assert!(fold < 15., "it folds {fold:.1}° at the middle loop");
}

#[test]
fn three_rectangles_of_lines_loft_smoothly_through_the_middle_one() {
    // Squares 1000, 600 and 1000 mm wide, 500 mm apart: Revit's loft curves through the middle one, its sides not folding
    // 44° there.
    let mut d = Definition::default();
    let loops: Vec<Vec<String>> =
        [(1000., 0.), (600., 500.), (1000., 1000.)].iter().map(|(s, z)| square(&mut d, rect([0., 0., *z], *s, *s))).collect();
    let mesh = loft(&mut d, &none(), &loops.concat()).unwrap();
    let fold = sharpest_side_fold(&mesh);
    assert!(fold < 15., "it folds {fold:.1}° at the middle loop");
}

#[test]
fn three_open_splines_loft_into_a_surface_smooth_through_the_middle_one() {
    let mut d = Definition::default();
    let curves: Vec<String> = [(0., 0.), (500., 300.), (1000., 0.)]
        .iter()
        .map(|(y, z)| {
            let ids = points(&mut d, &[[0., *y, *z], [500., *y, *z + 100.], [1000., *y, *z]]);
            d.add_spline(&ids, false).unwrap()
        })
        .collect();
    let mesh = loft(&mut d, &none(), &curves).unwrap();
    assert!(!mesh.closed);
    // Its sharpest fold, any way: across the middle spline, not 62° as two flat runs would meet.
    let normal = |f: &[usize; 3]| {
        let [a, b, c] = f.map(|i| mesh.vertices[i]);
        let n = cross(sub(b, a), sub(c, a));
        n.map(|x| x / norm(n))
    };
    let mut edges: BTreeMap<(usize, usize), Vec<P3>> = BTreeMap::new();
    for f in &mesh.faces {
        for i in 0..3 {
            edges.entry((f[i].min(f[(i + 1) % 3]), f[i].max(f[(i + 1) % 3]))).or_default().push(normal(f));
        }
    }
    let fold = edges.values().filter(|n| n.len() == 2).map(|n| dot(n[0], n[1]).clamp(-1., 1.).acos().to_degrees()).fold(0., f64::max);
    assert!(fold < 15., "it folds {fold:.1}°");
}

#[test]
fn five_closed_splines_loft_smoothly_through_each_of_them() {
    // Circles 500, 400, 500, 400 and 500 mm round, 500 mm apart: a solid that waists and swells, with no fold at a circle
    // (cones from one to the next would fold 22.6° there).
    let radii = [500., 400., 500., 400., 500.];
    let mut d = Definition::default();
    let rings: Vec<String> = radii
        .iter()
        .enumerate()
        .map(|(k, r)| {
            let ids = points(&mut d, &circle(*r, 500. * k as f64));
            d.add_spline(&ids, true).unwrap()
        })
        .collect();
    let mesh = loft(&mut d, &none(), &rings).unwrap();
    assert!(mesh.closed && mesh.signed_volume() > 0., "a solid");
    let (lo, hi) = bounds(&mesh);
    assert!(lo[2].abs() < 1e-6 && (hi[2] - 2000.).abs() < 1e-6, "{lo:?} {hi:?}");
    for (k, r) in radii.iter().enumerate() {
        let z = 500. * k as f64;
        let wide = mesh.vertices.iter().filter(|p| (p[2] - z).abs() < 1e-6).fold(0f64, |m, p| m.max(p[0].hypot(p[1])));
        assert!((wide - r).abs() < 1., "at {z} mm the loft is {wide:.1} round, its circle {r}");
    }
    let fold = sharpest_side_fold(&mesh);
    assert!(fold < 15., "it folds {fold:.1}°");
}

// --- 8b. Many points, seams of splines, open profiles drawn against each other ---------------------------------------------

/// A square `side` mm wide centred over the origin, `z` up, each side bowed 100 mm out and drawn through `through` points
/// (its two corners and the points between): the points round it, from its south-west corner, and where its sides break.
fn bowed_square(side: f64, z: f64, through: usize) -> (Vec<P3>, Vec<usize>) {
    let h = side / 2.;
    let corners = [[-h, -h], [h, -h], [h, h], [-h, h]];
    let out = [[0., -1.], [1., 0.], [0., 1.], [-1., 0.]];
    let mut ring = Vec::new();
    for k in 0..4 {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        for i in 0..through - 1 {
            let s = i as f64 / (through - 1) as f64;
            let bow = 100. * (std::f64::consts::PI * s).sin();
            ring.push([a[0] + (b[0] - a[0]) * s + out[k][0] * bow, a[1] + (b[1] - a[1]) * s + out[k][1] * bow, z]);
        }
    }
    (ring, (0..4).map(|k| k * (through - 1)).collect())
}

#[test]
fn loops_whose_sides_are_splines_through_six_and_seven_points_loft_into_a_solid() {
    // Two squares with their sides bowed out, each side one spline: through six points below, through seven above. The same
    // shape twice, a metre apart: the solid under it, a square metre and four bows of 100 mm (1000 · 100 · 2/π mm² each).
    let mut d = Definition::default();
    let mut curves = Vec::new();
    for (z, through) in [(0., 6), (1000., 7)] {
        let (at, breaks) = bowed_square(1000., z, through);
        let ring = points(&mut d, &at);
        curves.extend(drawn(&mut d, &ring, &breaks, &[Kind::Spline]));
    }
    let mesh = loft(&mut d, &none(), &curves).unwrap_or_else(|e| panic!("Revit lofts loops of any number of points; here: {e}"));
    let area = 1e6 + 4. * 1000. * 100. * 2. / std::f64::consts::PI;
    solid_of(&mesh, area * 1000., 0.02).unwrap();
}

#[test]
fn loops_whose_sides_are_splines_through_five_points_each_loft_into_a_solid() {
    // The same bowed squares, both drawn alike through five points a side: what the one above is measured against.
    let mut d = Definition::default();
    let mut curves = Vec::new();
    for z in [0., 1000.] {
        let (at, breaks) = bowed_square(1000., z, 5);
        let ring = points(&mut d, &at);
        curves.extend(drawn(&mut d, &ring, &breaks, &[Kind::Spline]));
    }
    let mesh = loft(&mut d, &none(), &curves).unwrap();
    let area = 1e6 + 4. * 1000. * 100. * 2. / std::f64::consts::PI;
    solid_of(&mesh, area * 1000., 0.02).unwrap();
}

#[test]
fn closed_splines_that_start_at_different_points_loft_into_a_cylinder_without_a_twist() {
    // Two closed splines through the same eight points of a circle 500 mm round, a metre apart; the upper one starts a quarter
    // of the way round. Revit joins them the short way: the cylinder between them, not one wrung a quarter turn into a waist.
    let mut d = Definition::default();
    let low = points(&mut d, &circle(500., 0.));
    let mut high = points(&mut d, &circle(500., 1000.));
    high.rotate_left(2);
    let a = d.add_spline(&low, true).unwrap();
    let b = d.add_spline(&high, true).unwrap();
    let mesh = loft(&mut d, &none(), &[a, b]).unwrap();
    assert!(mesh.closed, "a solid");
    let disc = std::f64::consts::PI * 500. * 500.;
    let v = mesh.signed_volume();
    assert!(v >= disc * 1000. * 0.97, "{v:.0} mm³ under the cylinder's {:.0}: wrung", disc * 1000.);
}

#[test]
fn open_lines_drawn_against_each_other_loft_into_the_flat_surface_between_them() {
    // One line drawn west to east, the other, 700 mm over it, east to west: Revit lofts the rectangle between them, not two
    // triangles meeting at a point (a bow tie).
    let mut d = Definition::default();
    let a = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.]]);
    let b = points(&mut d, &[[1000., 0., 700.], [0., 0., 700.]]);
    let curves = [d.add_chain(&a, false).unwrap(), d.add_chain(&b, false).unwrap()];
    let mesh = loft(&mut d, &none(), &curves).unwrap_or_else(|e| panic!("Revit lofts the two lines; here: {e}"));
    assert!(!mesh.closed);
    assert!((mesh.area() - 1000. * 700.).abs() < 1e-3, "{} mm², not the rectangle's 700000", mesh.area());
    // A bow tie's two halves face opposite ways (and have the rectangle's area between them all the same).
    let facing: Vec<f64> = mesh.faces.iter().map(|f| f.map(|i| mesh.vertices[i])).map(|[a, b, c]| cross(sub(b, a), sub(c, a))[1]).collect();
    assert!(facing.iter().all(|s| *s > 0.) || facing.iter().all(|s| *s < 0.), "a bow tie, its triangles facing {facing:?}");
}

// --- 8c. Loops that are flat, but not level; his other family's two loops --------------------------------------------------

#[test]
fn loops_of_two_point_splines_on_a_sloping_plane_loft_into_a_box() {
    // A rectangle 1000 by 800 mm on a plane that slopes 30°, and the same one 1000 mm off it square to the plane; each drawn
    // as four two-point splines, as his other family draws its loops. Level, the same loops loft into the box
    // (`a_loft_between_loops_on_offset_points_follows_the_types_offsets`); sloping, they must as well.
    let (s, c) = 30f64.to_radians().sin_cos();
    let on = |x: f64, y: f64, off: f64| [x, y * c - off * s, y * s + off * c];
    let mut d = Definition::default();
    let mut curves = Vec::new();
    for off in [0., 1000.] {
        let ring = points(&mut d, &[on(0., 0., off), on(1000., 0., off), on(1000., 800., off), on(0., 800., off)]);
        curves.extend(drawn(&mut d, &ring, &[0, 1, 2, 3], &[Kind::Spline]));
    }
    let mesh = loft(&mut d, &none(), &curves).unwrap_or_else(|e| panic!("Revit lofts loops on any plane; here: {e}"));
    solid_of(&mesh, 1000. * 800. * 1000., 1e-6).unwrap();
}

#[test]
fn loops_of_lines_on_a_sloping_plane_loft_into_a_box() {
    // The same sloping rectangles drawn as four lines each: what the one above is measured against.
    let (s, c) = 30f64.to_radians().sin_cos();
    let on = |x: f64, y: f64, off: f64| [x, y * c - off * s, y * s + off * c];
    let mut d = Definition::default();
    let mut curves = Vec::new();
    for off in [0., 1000.] {
        curves.extend(square(&mut d, [on(0., 0., off), on(1000., 0., off), on(1000., 800., off), on(0., 800., off)]));
    }
    let mesh = loft(&mut d, &none(), &curves).unwrap();
    solid_of(&mesh, 1000. * 800. * 1000., 1e-6).unwrap();
}

#[test]
fn two_loops_of_two_point_splines_over_points_moved_up_and_down_loft_into_a_solid() {
    // As his other family is built: four adaptive points, none level with another; over each a point `Offset` up and one
    // `ThicknessPlusOffset` up; a loop of four two-point splines round the lower points and one round the upper; the loft
    // between the two loops. Each loop is warped, and the solid between them is as thick as the type says all over.
    let v = values(10., 15.);
    let at = [[0., 0., -20.], [1040., 30., 10.], [1000., 820., 60.], [-30., 760., -5.]];
    let mut d = Definition::default();
    let p = adaptive(&mut d, &at);
    let lo: Vec<String> = p.iter().map(|id| over(&mut d, id, "Offset")).collect();
    let hi: Vec<String> = p.iter().map(|id| over(&mut d, id, "ThicknessPlusOffset")).collect();
    let a = drawn(&mut d, &lo, &[0, 1, 2, 3], &[Kind::Spline]);
    let b = drawn(&mut d, &hi, &[0, 1, 2, 3], &[Kind::Spline]);
    let mesh = loft(&mut d, &v, &[a, b].concat()).unwrap_or_else(|e| panic!("Revit lofts the two loops; here: {e}"));
    solid_of(&mesh, plan_area(&at) * 15., 0.01).unwrap();
}

// --- 9. Voids --------------------------------------------------------------------------------------------------------------

#[test]
fn a_void_loft_cuts_a_hole_through_a_solid_loft() {
    let mut d = Definition::default();
    let a = square(&mut d, rect([0., 0., 0.], 1000., 1000.));
    let b = square(&mut d, rect([0., 0., 1000.], 1000., 1000.));
    d.add_loft(&[a, b].concat(), false).unwrap();
    let hole: Vec<Vec<String>> = [-100., 500., 1100.].iter().map(|z| square(&mut d, rect([0., 0., *z], 200., 200.))).collect();
    let void = d.add_loft(&hole.concat(), true).unwrap();
    assert_eq!(d.nodes.iter().find(|n| n.id == void).map(|n| n.name.as_str()), Some("Void loft"));
    let v = shown_volume(&d, &none());
    assert!((v - (1e9 - 200. * 200. * 1000.)).abs() < 1e-3 * 1e9, "{v}");
}

#[test]
fn a_void_loft_through_tapering_loops_cuts_a_tapered_hole() {
    // A void from a square 400 mm wide below the solid to one 100 mm wide above it: the hole tapers as the void does.
    let mut d = Definition::default();
    let a = square(&mut d, rect([0., 0., 0.], 1000., 1000.));
    let b = square(&mut d, rect([0., 0., 1000.], 1000., 1000.));
    d.add_loft(&[a, b].concat(), false).unwrap();
    let low = square(&mut d, rect([0., 0., -500.], 500., 500.));
    let high = square(&mut d, rect([0., 0., 1500.], 100., 100.));
    d.add_loft(&[low, high].concat(), true).unwrap();
    // The void is 400 mm wide at 0 and 200 mm at 1000.
    let v = shown_volume(&d, &none());
    let want = 1e9 - frustum(400., 200., 1000.);
    assert!((v - want).abs() < 1e-3 * 1e9, "{v} not {want}");
}

#[test]
fn open_profiles_make_no_void_loft_and_say_why() {
    let mut d = Definition::default();
    let a = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.]]);
    let b = points(&mut d, &[[0., 0., 700.], [1000., 0., 700.]]);
    let curves = [d.add_chain(&a, false).unwrap(), d.add_chain(&b, false).unwrap()];
    let before = d.clone();
    let e = d.add_loft(&curves, true).unwrap_err();
    assert!(e.contains("void must be a closed solid"), "{e}");
    assert_eq!(d, before);
}

// --- 10. What can't be made says why ---------------------------------------------------------------------------------------

#[test]
fn a_loop_that_crosses_itself_makes_no_loft_and_says_so() {
    let mut d = Definition::default();
    let a = square(&mut d, [[0., 0., 0.], [1000., 1000., 0.], [1000., 0., 0.], [0., 1000., 0.]]);
    let b = square(&mut d, rect([500., 500., 1000.], 1000., 1000.));
    let before = d.clone();
    let e = loft(&mut d, &none(), &[a, b].concat()).unwrap_err();
    assert!(e.contains("self-intersects"), "{e}");
    assert_eq!(d, before, "nothing is kept");
}

#[test]
fn one_loop_alone_makes_no_loft_and_says_to_pick_two() {
    let mut d = Definition::default();
    let a = square(&mut d, rect([0., 0., 0.], 1000., 800.));
    let e = d.add_loft(&a, false).unwrap_err();
    assert!(e.contains("two or more profiles"), "{e}");
}

#[test]
fn open_and_closed_profiles_together_make_no_loft_and_say_to_close_them() {
    let mut d = Definition::default();
    let a = square(&mut d, rect([0., 0., 0.], 1000., 800.));
    let p = points(&mut d, &[[0., 0., 1000.], [1000., 0., 1000.]]);
    let open = d.add_chain(&p, false).unwrap();
    let e = d.add_loft(&[a, vec![open]].concat(), false).unwrap_err();
    assert!(e.contains("all closed or all open"), "{e}");
}
