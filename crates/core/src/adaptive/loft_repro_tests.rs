//! His loft through three closed loops, reproduced (forms campaign, 2026-12-23, a build of ca310c1eb). In the Nine-Point
//! Panel (`nine_point_panel`), its points moved off the grid, he put two points over each on its XY plane (up its Z by
//! `Offset` and `ThicknessPlusOffset`, as his other family does) and closed a thin upright strip round each row with four
//! curves: the spline through the row's upper points, the one through its lower points, and a short piece at each end. Create
//! Form's loft through the three strips, front to middle to back, made nothing, where Revit makes a thick curved panel. Each
//! test builds such a family in code and asserts what Revit does; one that fails is a finding the fix makes pass.

use super::*;

/// Nine's rows, front to back, each as Nine's spline through it runs: base, middle, top.
const ROWS: [[u32; 3]; 3] = [[1, 2, 3], [8, 9, 4], [7, 6, 5]];

/// Nine's points where the grid has them, 1200 apart.
const GRID: [(u32, P3); 9] = [
    (1, [0., 0., 0.]),
    (2, [1200., 0., 0.]),
    (3, [2400., 0., 0.]),
    (4, [2400., 1200., 0.]),
    (5, [2400., 2400., 0.]),
    (6, [1200., 2400., 0.]),
    (7, [0., 2400., 0.]),
    (8, [0., 1200., 0.]),
    (9, [1200., 1200., 0.]),
];

/// Nine's points dragged on the level, a little off the grid in plan: each row bows in plan, so its strip stands upright but
/// isn't flat.
const DRAGGED: [(u32, P3); 9] = [
    (1, [0., 0., 0.]),
    (2, [1200., 150., 0.]),
    (3, [2400., -60., 0.]),
    (4, [2400., 1120., 0.]),
    (5, [2400., 2460., 0.]),
    (6, [1140., 2500., 0.]),
    (7, [0., 2400., 0.]),
    (8, [50., 1200., 0.]),
    (9, [1240., 1320., 0.]),
];

/// Nine's points moved up and down only: each row bows up in its own upright plane, so its strip is flat, the middle row
/// 300 mm higher than the front one and the back row 60 mm. Each row is the front one lifted, so a loft from one to the next
/// stands its strips' height over the square the rows span, whichever way it runs between them.
const RAISED: [(u32, P3); 9] = [
    (1, [0., 0., 0.]),
    (2, [1200., 0., 120.]),
    (3, [2400., 0., 40.]),
    (4, [2400., 1200., 340.]),
    (5, [2400., 2400., 100.]),
    (6, [1200., 2400., 180.]),
    (7, [0., 2400., 60.]),
    (8, [0., 1200., 300.]),
    (9, [1200., 1200., 420.]),
];

/// Nine's points moved in plan as `DRAGGED` and up and down as `RAISED`.
fn warped() -> Vec<(u32, P3)> {
    DRAGGED.iter().zip(RAISED).map(|((n, p), (_, q))| (*n, [p[0], p[1], q[2]])).collect()
}

/// His other family's type A: the lower points `Offset` (10 mm) up, the upper `ThicknessPlusOffset` (Thickness + Offset,
/// 25 mm): a strip 15 mm high.
fn his_values() -> BTreeMap<String, Val> {
    BTreeMap::from([
        ("Offset".to_string(), Val::Number(10.)),
        ("Thickness".to_string(), Val::Number(15.)),
        ("ThicknessPlusOffset".to_string(), Val::Number(25.)),
    ])
}

/// What the short pieces at a strip's ends are drawn as.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sides {
    /// Two-point splines, as his other family's loops are drawn.
    Splines,
    Lines,
}

/// A strip's four curves: the spline through the row's upper points, the one through its lower points, and the short pieces at
/// the row's first point and at its last.
#[derive(Clone, Debug)]
struct Strip {
    upper: String,
    lower: String,
    first: String,
    last: String,
}

impl Strip {
    /// Picked round the loop from its upper spline: it, the short piece at the row's last point, the lower spline, the other.
    fn round(&self) -> Vec<String> {
        vec![self.upper.clone(), self.last.clone(), self.lower.clone(), self.first.clone()]
    }
}

/// Nine with its points moved to `at`, as dragging them in the family moves them (`move_point`).
fn moved(at: &[(u32, P3)]) -> Definition {
    let mut d = nine_point_panel();
    for (n, to) in at {
        let r = d.evaluate(&BTreeMap::new(), &d.preview);
        d.move_point(&format!("p{n}"), &r, *to).unwrap();
    }
    d
}

/// A point on point `on`'s XY plane, `up` its Z (a number or a formula of the family's parameters): `id`.
fn over(d: &mut Definition, id: &str, on: &str, up: Expr) {
    let transform = Transform { offset: [Expr::Number(0.), Expr::Number(0.), up], rotation: Default::default() };
    d.nodes.push(Node {
        id: id.into(),
        name: "Hosted point".into(),
        operation: Operation::Point { host: Host::Plane { point: on.into(), plane: Plane::Xy }, transform },
        appearance: Appearance::default(),
    });
}

/// Two points over each of Nine's, `lo{n}` `low` up its Z and `hi{n}` `high` up it.
fn raise(d: &mut Definition, low: &Expr, high: &Expr) {
    for n in 1..=9 {
        over(d, &format!("lo{n}"), &format!("p{n}"), low.clone());
        over(d, &format!("hi{n}"), &format!("p{n}"), high.clone());
    }
}

/// The strip round row `row` between its points' `lo` and `hi` points, its short pieces drawn as `sides` say. Its splines run
/// along the row as Nine's does and its short pieces down from the upper points; `backwards`, its splines from the row's
/// last point and its short pieces up.
fn strip(d: &mut Definition, row: [u32; 3], sides: Sides, backwards: bool) -> Strip {
    let ids = |stem: &str| -> Vec<String> {
        let mut v: Vec<String> = row.iter().map(|n| format!("{stem}{n}")).collect();
        if backwards {
            v.reverse();
        }
        v
    };
    let upper = d.add_spline(&ids("hi"), false).unwrap();
    let lower = d.add_spline(&ids("lo"), false).unwrap();
    let mut piece = |n: u32| {
        let mut ends = [format!("hi{n}"), format!("lo{n}")];
        if backwards {
            ends.reverse();
        }
        match sides {
            Sides::Splines => d.add_spline(&ends, false).unwrap(),
            Sides::Lines => d.add_chain(&ends, false).unwrap(),
        }
    };
    let first = piece(row[0]);
    let last = piece(row[2]);
    Strip { upper, lower, first, last }
}

/// His family: Nine with its points at `at`, two points over each `low` and `high` up, and a strip round each row, front,
/// middle and back, its short pieces drawn as `sides[k]` says and, `backwards[k]`, drawn the other way.
fn his(at: &[(u32, P3)], low: Expr, high: Expr, sides: [Sides; 3], backwards: [bool; 3]) -> (Definition, Vec<Strip>) {
    let mut d = moved(at);
    raise(&mut d, &low, &high);
    let strips = (0..3).map(|k| strip(&mut d, ROWS[k], sides[k], backwards[k])).collect();
    (d, strips)
}

/// His family with strips `low` to `high` mm up, all drawn alike, their short pieces two-point splines.
fn plain(at: &[(u32, P3)], low: f64, high: f64) -> (Definition, Vec<Strip>) {
    his(at, Expr::Number(low), Expr::Number(high), [Sides::Splines; 3], [false; 3])
}

/// Each strip picked round its loop from its upper spline, front to back.
fn picked(strips: &[Strip]) -> Vec<String> {
    strips.iter().flat_map(Strip::round).collect()
}

/// The loft Create Form's Loft makes through `curves`, as the window makes it (`add_loft_in` with the type's `values`), and its
/// mesh as the family then evaluates it; else why none was made.
fn loft(d: &mut Definition, values: &BTreeMap<String, Val>, curves: &[String]) -> Result<Mesh, String> {
    let id = d.add_loft_in(values, Frame::default(), curves, false)?;
    let r = d.evaluate(values, &d.preview);
    match r.values.get(&id) {
        Some(Evaluated::Form { mesh, .. }) => Ok(mesh.clone()),
        _ => Err(format!("`{id}` was kept but evaluates to no form: {:?}", r.diagnostics)),
    }
}

/// The mesh of form `id` of `d`, evaluated with `values`.
fn form(d: &Definition, values: &BTreeMap<String, Val>, id: &str) -> Mesh {
    let r = d.evaluate(values, &d.preview);
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => mesh.clone(),
        other => panic!("`{id}` is no form: {other:?} {:?}", r.diagnostics),
    }
}

/// The lowest and the highest of `mesh`'s vertices, each way.
fn bounds(mesh: &Mesh) -> (P3, P3) {
    mesh.vertices.iter().fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(lo, hi), p| {
        ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])])
    })
}

/// The widest angle, degrees, between two triangles of `mesh` that share an edge and lie more level than steep: the sharpest
/// fold of a panel's top or of its underside, its upright ends and sides left out.
fn sharpest_fold(mesh: &Mesh) -> f64 {
    let normal = |f: &[usize; 3]| {
        let [a, b, c] = f.map(|i| mesh.vertices[i]);
        let n = cross(sub(b, a), sub(c, a));
        let l = norm(n);
        n.map(|x| x / l)
    };
    let mut edges: BTreeMap<(usize, usize), Vec<P3>> = BTreeMap::new();
    for f in &mesh.faces {
        let n = normal(f);
        if n[2].abs() < 0.5 {
            continue;
        }
        for i in 0..3 {
            let (a, b) = (f[i], f[(i + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(n);
        }
    }
    edges.values().filter(|ns| ns.len() == 2).map(|ns| dot(ns[0], ns[1]).clamp(-1., 1.).acos().to_degrees()).fold(0., f64::max)
}

/// How far, in plan, `p` is from the polyline through `row`'s points.
fn off_row(p: P3, row: &[P3]) -> f64 {
    row.windows(2)
        .map(|w| {
            let (ab, ap) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [p[0] - w[0][0], p[1] - w[0][1]]);
            let t = ((ab[0] * ap[0] + ab[1] * ap[1]) / (ab[0] * ab[0] + ab[1] * ab[1])).clamp(0., 1.);
            (ap[0] - t * ab[0]).hypot(ap[1] - t * ab[1])
        })
        .fold(f64::INFINITY, f64::min)
}

/// Whether `mesh` is the panel a loft through upright strips `thickness` mm high makes over a plan of `plan` mm²: a closed
/// solid of their height times that, within `tolerance` of it (a fraction); else what it is.
fn panel_of(mesh: &Mesh, thickness: f64, plan: f64, tolerance: f64) -> Result<(), String> {
    if !mesh.closed {
        return Err("the loft through closed loops is no solid".into());
    }
    let (want, got) = (thickness * plan, mesh.signed_volume());
    if (got - want).abs() > tolerance * want {
        return Err(format!("its volume is {got:.0} mm³, not {want:.0} ({thickness} mm thick over {plan:.0} mm²)"));
    }
    Ok(())
}

// --- 1. His family, built in code ---------------------------------------------------------------------------------------

#[test]
fn his_loft_through_three_thin_strips_makes_a_thick_panel() {
    // Nine's points dragged on the level; his strips 10 to 25 mm up their points, through his parameters.
    let values = his_values();
    let (mut d, strips) =
        his(&DRAGGED, Expr::Formula("Offset".into()), Expr::Formula("ThicknessPlusOffset".into()), [Sides::Splines; 3], [false; 3]);
    let plan = form(&d, &values, "panel").area();
    let mesh = loft(&mut d, &values, &picked(&strips)).unwrap_or_else(|e| panic!("Revit lofts through the three strips; here: {e}"));
    panel_of(&mesh, 15., plan, 0.02).unwrap();
    let (lo, hi) = bounds(&mesh);
    assert!((lo[2] - 10.).abs() < 1e-6 && (hi[2] - 25.).abs() < 1e-6, "between its strips' 10 and 25 mm: {lo:?} {hi:?}");
}

// --- 2. Narrowed down: each change on its own -----------------------------------------------------------------------------

#[test]
fn two_of_his_thin_strips_loft_into_a_panel_as_three_do() {
    // The front and middle strips only.
    let values = his_values();
    let (mut d, strips) =
        his(&DRAGGED, Expr::Formula("Offset".into()), Expr::Formula("ThicknessPlusOffset".into()), [Sides::Splines; 3], [false; 3]);
    let curves: Vec<String> = strips[..2].iter().flat_map(Strip::round).collect();
    let mesh = loft(&mut d, &values, &curves).unwrap_or_else(|e| panic!("Revit lofts through two strips; here: {e}"));
    assert!(mesh.closed && mesh.signed_volume() > 0., "a solid");
    let (lo, hi) = bounds(&mesh);
    assert!((lo[2] - 10.).abs() < 1e-6 && (hi[2] - 25.).abs() < 1e-6, "{lo:?} {hi:?}");
}

#[test]
fn his_thin_strips_with_lines_for_their_short_pieces_loft_as_well() {
    // Each strip's short pieces drawn as lines rather than two-point splines.
    let values = his_values();
    let (mut d, strips) =
        his(&DRAGGED, Expr::Formula("Offset".into()), Expr::Formula("ThicknessPlusOffset".into()), [Sides::Lines; 3], [false; 3]);
    let plan = form(&d, &values, "panel").area();
    let mesh = loft(&mut d, &values, &picked(&strips)).unwrap_or_else(|e| panic!("Revit lofts through the three strips; here: {e}"));
    panel_of(&mesh, 15., plan, 0.02).unwrap();
}

#[test]
fn a_closed_spline_round_each_of_his_rows_lofts_into_a_solid() {
    // One curve a loop: the closed spline through the row's upper points and back through its lower ones.
    let values = his_values();
    let mut d = moved(&DRAGGED);
    raise(&mut d, &Expr::Formula("Offset".into()), &Expr::Formula("ThicknessPlusOffset".into()));
    let rings: Vec<String> = ROWS
        .iter()
        .map(|[a, b, c]| {
            let round = [format!("hi{a}"), format!("hi{b}"), format!("hi{c}"), format!("lo{c}"), format!("lo{b}"), format!("lo{a}")];
            d.add_spline(&round, true).unwrap()
        })
        .collect();
    let mesh = loft(&mut d, &values, &rings).unwrap_or_else(|e| panic!("Revit lofts through three closed splines; here: {e}"));
    assert!(mesh.closed && mesh.signed_volume() > 0., "a solid");
}

#[test]
fn his_strips_loft_into_a_box_where_nines_points_are_on_the_grid() {
    // Unwarped, each strip is a flat rectangle 2400 by 15 mm upright over its row: the loft through them is a box.
    let values = his_values();
    let (mut d, strips) =
        his(&GRID, Expr::Formula("Offset".into()), Expr::Formula("ThicknessPlusOffset".into()), [Sides::Splines; 3], [false; 3]);
    let mesh = loft(&mut d, &values, &picked(&strips)).unwrap_or_else(|e| panic!("Revit lofts through the three strips; here: {e}"));
    panel_of(&mesh, 15., 2400. * 2400., 1e-6).unwrap();
}

#[test]
fn flat_strips_of_a_grid_warped_up_and_down_loft_into_its_panel() {
    // Moved up and down only, each row stays in its upright plane and its strip is flat; the solid is its strips' height over
    // the square the rows span, however it runs between them.
    for (low, high) in [(10., 25.), (100., 300.)] {
        let (mut d, strips) = plain(&RAISED, low, high);
        let mesh = loft(&mut d, &BTreeMap::new(), &picked(&strips))
            .unwrap_or_else(|e| panic!("Revit lofts through the flat strips {low} to {high} mm up; here: {e}"));
        panel_of(&mesh, high - low, 2400. * 2400., 1e-6).unwrap_or_else(|e| panic!("{low} to {high} mm: {e}"));
    }
}

#[test]
fn nines_border_at_two_heights_lofts_into_the_panel() {
    // Loops lying flat instead of upright strips: Nine's border drawn round its lower points and again round its upper ones, as
    // his other family's two loops are, and lofted from one to the other.
    let values = his_values();
    let mut d = moved(&DRAGGED);
    raise(&mut d, &Expr::Formula("Offset".into()), &Expr::Formula("ThicknessPlusOffset".into()));
    let plan = form(&d, &values, "panel").area();
    let mut border = |stem: &str| -> Vec<String> {
        [[1, 2, 3], [3, 4, 5], [5, 6, 7], [7, 8, 1]]
            .iter()
            .map(|side| d.add_spline(&side.map(|n| format!("{stem}{n}")), false).unwrap())
            .collect()
    };
    let curves = [border("lo"), border("hi")].concat();
    let mesh = loft(&mut d, &values, &curves).unwrap_or_else(|e| panic!("Revit lofts the border's two loops; here: {e}"));
    panel_of(&mesh, 15., plan, 0.02).unwrap();
}

#[test]
fn his_strips_loft_with_his_points_moved_up_and_down_as_well() {
    // Dragged in plan and moved up and down: each strip is upright and curved both ways.
    let values = his_values();
    let (mut d, strips) =
        his(&warped(), Expr::Formula("Offset".into()), Expr::Formula("ThicknessPlusOffset".into()), [Sides::Splines; 3], [false; 3]);
    let mesh = loft(&mut d, &values, &picked(&strips)).unwrap_or_else(|e| panic!("Revit lofts through the three strips; here: {e}"));
    assert!(mesh.closed && mesh.signed_volume() > 0., "a solid");
}

#[test]
fn the_ends_of_a_loft_through_bowed_strips_are_the_strips_themselves() {
    // Strips 200 mm high over Nine's points dragged on the level, which loft today: the loft's front and back faces are the
    // strips its end loops close round, upright over their rows, not flat triangles cut across the rows' bow.
    let (mut d, strips) = plain(&DRAGGED, 100., 300.);
    let mesh = loft(&mut d, &BTreeMap::new(), &picked(&strips)).unwrap_or_else(|e| panic!("Revit lofts through the strips; here: {e}"));
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    let mut wrong: Vec<(f64, String)> = Vec::new();
    for (end, strip) in [("front", &strips[0]), ("back", &strips[2])] {
        // A point within 1 mm of the row in plan is on the strip (the row's chords lie within that of its spline); a triangle of
        // the end, all three corners on the strip, runs off it when its middle is 2 mm off.
        let row = chain::join(std::slice::from_ref(&strip.lower), &r).unwrap().samples();
        let on = |p: P3| off_row(p, &row) < 1. && (100. - 1e-6..=300. + 1e-6).contains(&p[2]);
        let mut faces = 0;
        for f in &mesh.faces {
            let [a, b, c] = f.map(|i| mesh.vertices[i]);
            if !(on(a) && on(b) && on(c)) {
                continue;
            }
            faces += 1;
            let off = off_row(mul(add(add(a, b), c), 1. / 3.), &row);
            if off > 2. {
                wrong.push((off, format!("the {end} one, {a:.0?} {b:.0?} {c:.0?}")));
            }
        }
        assert!(faces > 0, "the loft has a {end} face");
    }
    wrong.sort_by(|a, b| b.0.total_cmp(&a.0));
    assert!(
        wrong.is_empty(),
        "{} triangles of the loft's ends run off their strips, the farthest {:.0} mm: {}",
        wrong.len(),
        wrong.first().map_or(0., |w| w.0),
        wrong.first().map_or("", |w| w.1.as_str())
    );
}

#[test]
fn a_loft_through_three_strips_passes_smoothly_through_the_middle_one() {
    // The middle row raised: Revit's loft runs smoothly up to the middle strip and down from it, as Nine's own panel through its
    // three splines does, not two flat runs meeting at a fold along the middle strip.
    let (mut d, strips) = plain(&RAISED, 0., 200.);
    let own = sharpest_fold(&form(&d, &BTreeMap::new(), "panel"));
    let mesh = loft(&mut d, &BTreeMap::new(), &picked(&strips)).unwrap_or_else(|e| panic!("Revit lofts through the strips; here: {e}"));
    let fold = sharpest_fold(&mesh);
    assert!(fold < 8., "it folds {fold:.1}° (Nine's panel through the same rows, at most {own:.1}°)");
}

#[test]
fn short_pieces_drawn_as_lines_or_as_splines_make_the_same_loft() {
    // A two-point spline is the straight line between its points: whichever each strip's short pieces are, the strips are the
    // same loops and the loft the same solid, 200 mm over the square the rows span.
    let combinations = [
        [Sides::Splines, Sides::Splines, Sides::Splines],
        [Sides::Lines, Sides::Lines, Sides::Lines],
        [Sides::Lines, Sides::Splines, Sides::Lines],
        [Sides::Splines, Sides::Lines, Sides::Splines],
    ];
    let mut wrong = Vec::new();
    for sides in combinations {
        let (mut d, strips) = his(&RAISED, Expr::Number(100.), Expr::Number(300.), sides, [false; 3]);
        let made = loft(&mut d, &BTreeMap::new(), &picked(&strips)).and_then(|m| panel_of(&m, 200., 2400. * 2400., 1e-3));
        if let Err(e) = made {
            wrong.push(format!("{sides:?}: {e}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_order_a_strips_curves_are_picked_in_does_not_change_the_loft() {
    // Revit takes the curves of a closed loop as the loop, whichever was picked first; the loops are lofted in the order picked.
    let (d, strips) = plain(&RAISED, 100., 300.);
    let s = &strips;
    let orders: [(&str, Vec<String>); 4] = [
        ("each from its upper spline", picked(s)),
        (
            "the middle one from its lower spline",
            [s[0].round(), vec![s[1].lower.clone(), s[1].first.clone(), s[1].upper.clone(), s[1].last.clone()], s[2].round()].concat(),
        ),
        (
            "the back one from a short piece",
            [s[0].round(), s[1].round(), vec![s[2].first.clone(), s[2].lower.clone(), s[2].last.clone(), s[2].upper.clone()]].concat(),
        ),
        (
            "each from the short piece at its last point",
            s.iter().flat_map(|k| [k.last.clone(), k.upper.clone(), k.first.clone(), k.lower.clone()]).collect(),
        ),
    ];
    let mut wrong = Vec::new();
    for (how, curves) in orders {
        let made = loft(&mut d.clone(), &BTreeMap::new(), &curves).and_then(|m| panel_of(&m, 200., 2400. * 2400., 1e-3));
        if let Err(e) = made {
            wrong.push(format!("picked {how}: {e}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_strip_drawn_the_other_way_round_lofts_the_same() {
    // A strip's splines drawn from its row's last point and its short pieces drawn up are the same loop: the loft is the same,
    // whichever strips are drawn so.
    let mut wrong = Vec::new();
    for backwards in [[false, true, false], [true, false, false], [true, true, true]] {
        let (mut d, strips) = his(&RAISED, Expr::Number(100.), Expr::Number(300.), [Sides::Splines; 3], backwards);
        let made = loft(&mut d, &BTreeMap::new(), &picked(&strips)).and_then(|m| panel_of(&m, 200., 2400. * 2400., 1e-3));
        if let Err(e) = made {
            wrong.push(format!("drawn backwards {backwards:?}: {e}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
