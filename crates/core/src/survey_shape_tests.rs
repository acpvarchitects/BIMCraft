//! Surveys on walls whose faces a batter or a survey reshaped: the chart of a battered face follows its slope, and what a
//! flat host measures stays the same to the last bit.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::face::{Chart, FaceId, Surface};
use crate::geom::P2;
use crate::model::{Element, Id};
use crate::survey_area::parts::{Breakdown, cut_reason, measure};

fn run(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn ids(value: &Value) -> Vec<Id> {
    value["ids"].as_array().unwrap().iter().map(|id| id.as_u64().unwrap()).collect()
}

fn id_of(value: &Value) -> Id {
    value["id"].as_u64().unwrap()
}

fn near(got: f64, want: f64, by: f64, what: &str) {
    assert!((got - want).abs() <= by, "{what}: {got}, not {want}");
}

fn near_point(got: [f64; 3], want: [f64; 3], what: &str) {
    for (g, w) in got.into_iter().zip(want) {
        assert!((g - w).abs() <= 1e-6, "{what}: {got:?}, not {want:?}");
    }
}

/// 20 mm of plaster, 460 of rubble, 20 of plaster.
fn session() -> Session {
    let mut s = Session::new();
    run(
        &mut s,
        "type",
        json!({"category": "wall", "name": "Historic - 500mm", "layers": [
            {"function": "finish", "material": "Plaster", "thickness": 20},
            {"function": "structure", "material": "Brick", "thickness": 460},
            {"function": "finish", "material": "Plaster", "thickness": 20},
        ]}),
    );
    s
}

/// Walls 3 m tall about their centre line, exterior to the left of the way they are drawn.
fn walls(s: &mut Session, points: Value) -> Vec<Id> {
    ids(&run(s, "wall", json!({"points": points, "type": "Historic - 500mm", "height": 3000, "location": "centre"})))
}

fn chart(s: &Session, host: Id, face: FaceId) -> Chart {
    s.model.face_chart(s.model.guid(host), face).unwrap()
}

fn rect(u0: f64, v0: f64, u1: f64, v1: f64) -> Value {
    json!([[u0, v0], [u1, v0], [u1, v1], [u0, v1]])
}

fn survey(s: &mut Session, host: Id, face: &str, outline: Value) -> Value {
    run(s, "survey_area", json!({"host": host, "face": face, "outline": outline, "condition": "crust"}))
}

/// Where the face's outline lies in `(u, v)`, corners alone.
fn has_corner(chart: &Chart, u: f64, v: f64) {
    assert!(chart.outline.iter().flatten().any(|q| q.dist(P2(u, v)) < 1e-6), "no corner at ({u}, {v}): {:?}", chart.outline);
}

#[test]
fn a_battered_face_is_charted_along_its_slope() {
    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let outer = ids(&run(&mut s, "create_parts", json!({"id": w})))[0];
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));

    let area = survey(&mut s, w, "exterior", rect(1000.0, 500.0, 2000.0, 1500.0));
    near(area["net_area"].as_f64().unwrap(), 1e6 * 1.01f64.sqrt(), 1e-3, "a square metre of elevation on the slope");
    assert_eq!(area["conflict"], Value::Null);
    // Two edges run level and two up the slope.
    near(area["perimeter"].as_f64().unwrap(), 2000.0 + 2000.0 * 1.01f64.sqrt(), 1e-5, "its perimeter");

    let faces = run(&mut s, "faces", json!({"id": w, "face": "exterior", "at": [[1000, 3000]]}));
    let face = &faces["faces"][0];
    let whole = 4e6 * 3.0f64.hypot(0.3);
    near(face["area"].as_f64().unwrap(), whole, 1e-2, "the whole face");
    let point: [f64; 3] = std::array::from_fn(|i| face["at"][0]["point"][i].as_f64().unwrap());
    near_point(point, [1000.0, 550.0, 3000.0], "its top edge");
    let normal: [f64; 3] = std::array::from_fn(|i| face["at"][0]["normal"][i].as_f64().unwrap());
    let long = 1.01f64.sqrt();
    near_point(normal, [0.0, 1.0 / long, -0.1 / long], "it leans out, so it looks down");
    assert!(matches!(chart(&s, w, FaceId::Exterior).surface, Surface::FacetedSide { .. }));

    // The face of the outer plaster is the same surface.
    let Some(Element::Part(part)) = s.model.elements.get(outer) else { panic!("no part {outer}") };
    near(s.model.part_quantities(part).unwrap().0.unwrap(), whole, 1.0, "the plaster's net area");

    // The area is drawn on the slope, 2 mm out.
    let Some(Element::SurveyArea(a)) = s.model.elements.get(id_of(&area)) else { panic!("no survey area") };
    let drawn = s.model.survey_decal(a);
    assert!(!drawn.is_empty());
    for [_, y, z] in drawn.into_iter().flatten() {
        near(y, 250.0 + z * 0.1 + crate::survey_area::LIFT, 1e-6, "the survey drawn on the slope");
    }

    // The plumb side is as it was; battered in by 100, it follows its own slope.
    assert!(matches!(chart(&s, w, FaceId::Interior).surface, Surface::Side { .. }));
    run(&mut s, "batter", json!({"id": w, "face": "interior", "top": -100}));
    let inside = chart(&s, w, FaceId::Interior);
    near(inside.area(), 4e6 * 3.0f64.hypot(0.1), 1e-2, "the interior face");
    near_point(inside.point(P2(1000.0, 1500.0)), [1000.0, -200.0, 1500.0], "the interior halfway up");
}

#[test]
fn a_profiled_batter_is_charted_stretch_by_stretch() {
    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "profile": [[1000, 80], [3000, 120]]}));
    // Half of it out by 80 in a metre, half by 40 in two.
    let area = survey(&mut s, w, "exterior", rect(1000.0, 500.0, 2000.0, 1500.0));
    let want = 5e5 * 1.0f64.hypot(0.08) + 5e5 * 1.0f64.hypot(0.02);
    near(area["net_area"].as_f64().unwrap(), want, 1e-3, "the two stretches");
    near(want, 1_001_697.438, 1e-3, "worked out by hand");
    let side = chart(&s, w, FaceId::Exterior);
    near_point(side.point(P2(1000.0, 1000.0)), [1000.0, 330.0, 1000.0], "where it bends");
    near_point(side.point(P2(1000.0, 2000.0)), [1000.0, 350.0, 2000.0], "halfway up the second stretch");

    // Past its last point a profile is plumb.
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "profile": [[1000, 100]]}));
    let side = chart(&s, w, FaceId::Exterior);
    near(side.area(), 4e6 * (1.01f64.sqrt() + 2.0), 1e-2, "a scarp and the plumb wall over it");
    near_point(side.point(P2(1000.0, 3000.0)), [1000.0, 350.0, 3000.0], "over the scarp");
}

#[test]
fn a_battered_walls_ends_top_and_bottom_are_charted_as_wide_as_it_is() {
    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "profile": [[1000, 200], [3000, 300]]}));
    run(&mut s, "batter", json!({"id": w, "face": "interior", "top": -100}));
    // From the exterior's 0, -200 and -300 to the interior's 500 less 100 in proportion to the height.
    let widths = (500.0 + 700.0 - 100.0 / 3.0) / 2.0 * 1000.0 + (700.0 - 100.0 / 3.0 + 700.0) / 2.0 * 2000.0;
    for face in [FaceId::Start, FaceId::End] {
        let end = chart(&s, w, face);
        near(end.area(), widths, 1e-3, "an end");
        for (u, v) in [(0.0, 0.0), (-200.0, 1000.0), (-300.0, 3000.0), (400.0, 3000.0), (500.0, 0.0)] {
            has_corner(&end, u, v);
        }
    }
    let top = chart(&s, w, FaceId::Top);
    near(top.area(), 4000.0 * 700.0, 1e-3, "the top");
    has_corner(&top, 4000.0, 550.0);
    has_corner(&top, 0.0, -150.0);
    let bottom = chart(&s, w, FaceId::Bottom);
    near(bottom.area(), 4000.0 * 500.0, 1e-3, "the bottom, where nothing leans yet");
    // What lies over the slope is on the end now: no conflict.
    let area = survey(&mut s, w, "end", rect(-200.0, 1500.0, 0.0, 2500.0));
    near(area["net_area"].as_f64().unwrap(), 2e5, 1e-3, "past the nominal face");
    assert_eq!(area["conflict"], Value::Null);
}

#[test]
fn a_battered_mitre_is_charted_to_its_shortened_corner() {
    let mut s = Session::new();
    // With no layers the mitre is one straight cut from corner to corner.
    run(&mut s, "type", json!({"category": "wall", "name": "Plain", "thickness": 500}));
    let points = json!([[0, 0], [4000, 0], [4000, -3000]]);
    let made = ids(&run(&mut s, "wall", json!({"points": points, "type": "Plain", "height": 3000, "location": "centre"})));
    run(&mut s, "batter", json!({"id": made[0], "face": "exterior", "top": -300}));
    let side = chart(&s, made[0], FaceId::Exterior);
    let stretch = 1.01f64.sqrt();
    // The corner slides in along the mitre with the face: its end is at 4250 - v / 10.
    has_corner(&side, 4250.0, 0.0);
    has_corner(&side, 3950.0, 3000.0);
    near(side.area(), 12.3e6 * stretch, 1e-2, "the side up to its corner");
    // From v = 2500 up the end cuts a triangle 500 by 50 off it, no mistake of the survey's.
    let area = survey(&mut s, made[0], "exterior", rect(3500.0, 2000.0, 4000.0, 3000.0));
    near(area["net_area"].as_f64().unwrap(), 487_500.0 * stretch, 1e-3, "the survey up to the corner");
    assert_eq!(area["conflict"], Value::Null);
    // Off the shortened end the face carries on along its slope.
    near_point(side.point(P2(4000.0, 3000.0)), [4000.0, -50.0, 3000.0], "past the corner");
}

#[test]
fn an_attached_battered_face_is_plumb_below_its_base_and_leans_on_above_its_top() {
    for (offset, attach, area, at, y) in
        [(-500.0, "attach_base", 2e6 + 12e6 * 1.01f64.sqrt(), -300.0, 250.0), (4200.0, "attach_top", 16e6 * 1.01f64.sqrt(), 4000.0, 650.0)]
    {
        let mut s = session();
        run(&mut s, "type", json!({"category": "floor", "name": "Slab", "layers": [{"function": "structure", "thickness": 200}]}));
        let floor = id_of(&run(
            &mut s,
            "floor",
            json!({"type": "Slab", "offset": offset, "boundary": [[-1000, -1000], [5000, -1000], [5000, 1000], [-1000, 1000]]}),
        ));
        let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
        run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
        let ends = [FaceId::Start, FaceId::Top].map(|face| chart(&s, w, face).area());
        near(ends[0], 1.95e6, 1e-3, "the end before it is attached");
        run(&mut s, "modify", json!({"id": w, attach: floor}));
        let side = chart(&s, w, FaceId::Exterior);
        assert!(matches!(side.surface, Surface::FacetedSide { .. }));
        near(side.area(), area, 1e-1, attach);
        near_point(side.point(P2(1000.0, at)), [1000.0, y, at], attach);
        // An attached wall's end and top keep the wall's nominal width.
        near(chart(&s, w, FaceId::Top).area(), 4000.0 * 500.0, 1e-3, "the attached wall's top");
    }
}

#[test]
fn an_arc_and_a_wall_joined_to_a_leaning_one_keep_the_nominal_faces() {
    let mut s = session();
    let arc = ids(&run(&mut s, "wall", json!({"points": [[0, 9000], [4000, 9000]], "arc": 90, "height": 3000})))[0];
    let upright = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    run(&mut s, "wall", json!({"points": [[4000, 0], [4000, -3000]], "type": "Historic - 500mm", "height": 3000, "slant": 10}));
    for w in [arc, upright] {
        let before = chart(&s, w, FaceId::Exterior).area();
        let around = [FaceId::Start, FaceId::Top, FaceId::Bottom];
        let nominal = around.map(|face| chart(&s, w, face).area());
        run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 40}));
        let side = chart(&s, w, FaceId::Exterior);
        assert!(matches!(side.surface, Surface::Side { .. }), "wall {w}");
        near(side.area(), before, before * 0.02, "about its nominal area");
        assert_eq!(around.map(|face| chart(&s, w, face).area()), nominal, "wall {w}: as wide as its nominal sides");
    }
}

/// A breakdown's numbers, bit for bit: net, uncovered, then the area and the volume of each share.
fn bits(b: &Breakdown) -> Vec<u64> {
    let shares = b.shares.iter().flat_map(|share| std::iter::once(share.area_mm2).chain(share.volume_mm3));
    [b.net_mm2, b.uncovered_mm2].into_iter().chain(shares).map(f64::to_bits).collect()
}

/// Surveys on hosts that do not bend, each measured on its host's Parts. At a layered corner the core of the wall of the
/// lower GUID runs through, and GUIDs are drawn at random: `through` says which way the corner has to come out.
fn flat_hosts(battered: bool, through: bool) -> Vec<(&'static str, Vec<u64>)> {
    let corner = json!([[0, 0], [4000, 0], [4000, -3000]]);
    let (mut s, mitred) = (0..64)
        .find_map(|_| {
            let mut s = session();
            let made = walls(&mut s, corner.clone());
            ((s.model.guid(made[0]) < s.model.guid(made[1])) == through).then_some((s, made[0]))
        })
        .unwrap();
    if battered {
        let far = walls(&mut s, json!([[0, 20000], [4000, 20000]]))[0];
        run(&mut s, "create_parts", json!({"id": far}));
        run(&mut s, "batter", json!({"id": far, "face": "exterior", "top": 300}));
    }
    let mut areas = Vec::new();
    let mut add = |s: &mut Session, name, host: Id, face: &str, outline: Value, holes: Value| {
        let params = json!({"host": host, "face": face, "outline": outline, "holes": holes, "depth": 7.3, "condition": "crust"});
        areas.push((name, id_of(&run(s, "survey_area", params))));
    };
    run(&mut s, "create_parts", json!({"id": mitred}));
    add(&mut s, "mitred exterior", mitred, "exterior", json!([[2900.3, 510.7], [4000, 333.3], [3990.1, 2107.9]]), json!([]));
    // The interior ends at the mitre, 250 mm before the location line does.
    add(&mut s, "mitred interior", mitred, "interior", json!([[2900.3, 510.7], [4000, 333.3], [3990.1, 2107.9]]), json!([]));
    add(&mut s, "free end", mitred, "start", json!([[3.3, 500.1], [495.7, 512.9], [250.9, 1477.7]]), json!([]));
    add(&mut s, "mitred top", mitred, "top", json!([[2900.3, -240.1], [3700.9, -231.7], [3500.3, 240.3]]), json!([]));

    let divided = walls(&mut s, json!([[0, 5000], [4000, 5000]]))[0];
    let outer = ids(&run(&mut s, "create_parts", json!({"id": divided})))[0];
    let slanted = json!({"point": [1500, 5000, 1000], "normal": [1, 0, 0.3]});
    run(&mut s, "divide_parts", json!({"id": outer, "cuts": [{"cut": {"plane": slanted}, "gap": 100}]}));
    run(&mut s, "type", json!({"category": "window", "name": "Square", "width": 1000, "height": 1000, "sill": 1000}));
    run(&mut s, "window", json!({"wall": divided, "offset": 2500, "type": "Square"}));
    let holed = json!([[[700.7, 700.3], [990.1, 720.9], [810.3, 1250.7]]]);
    add(&mut s, "divided, with a window and a hole", divided, "exterior", rect(500.3, 500.9, 3500.7, 2500.1), holed);

    // A slab that rises three in four: its slope is exact.
    let slab = id_of(&run(&mut s, "floor", json!({"boundary": [[10000, 0], [14000, 0], [14000, 3000], [10000, 3000]]})));
    run(&mut s, "edit_shape", json!({"id": slab, "points": [{"at": [14000, 0], "z": 3000}, {"at": [14000, 3000], "z": 3000}]}));
    run(&mut s, "create_parts", json!({"id": slab}));
    add(&mut s, "sloped slab", slab, "top", json!([[10500.3, 500.1], [12000.9, 733.3], [11111.1, 2222.2]]), json!([]));

    areas
        .into_iter()
        .map(|(name, id)| {
            let Some(Element::SurveyArea(area)) = s.model.elements.get(id) else { panic!("{name}: no survey area") };
            (name, bits(&measure(&s.model, area).unwrap_or_else(|error| panic!("{name}: {error}"))))
        })
        .collect()
}

/// The bits [`flat_hosts`] gave before a battered face was charted along its slope, the first wall's core stopping at the
/// corner and then running through it.
const RECORDED: [&[(&str, &[u64])]; 2] = [
    &[
        ("mitred exterior", &[0x412dc04b5c28f5c2, 0x0000000000000000, 0x412dc04b5c28f5c0, 0x415b25de5db22d0c]),
        ("mitred interior", &[0x4121ec528b08911f, 0x0000000000000000, 0x4121ec528b08911f, 0x41505ad81ede379f]),
        (
            "free end",
            &[
                0x410d2fe3d70a3d71,
                0x0000000000000000,
                0x4081179210e6a805,
                0x40af316a920b5909,
                0x410d0f84cc0319f7,
                0x413a848f93c2d47e,
                0x407e8ef1ec79a387,
                0x40abe26ff4956538,
            ],
        ),
        (
            "mitred top",
            &[
                0x41072ac0f5c28f5c,
                0x0000000000000000,
                0x405632e3ff17c223,
                0x408441a33f2c1459,
                0x41069660d125fbfe,
                0x41349c6b8ba5dc58,
                0x40b2333903960cb9,
                0x40e09b8a6cdf5202,
            ],
        ),
        (
            "divided, with a window and a hole",
            &[0x4152c4936b851eb8, 0x41097a94dc9f85c0, 0x414861710210c660, 0x41763f50b848e837, 0x413720190e5efd66, 0x41651a16dd1d1407],
        ),
        ("sloped slab", &[0x4137494a70000002, 0x0000000000000000, 0x4137494a70000002, 0x41653fad86333335]),
    ],
    &[
        ("mitred exterior", &[0x412dc04b5c28f5c2, 0x0000000000000000, 0x412dc04b5c28f5c0, 0x415b25de5db22d0c]),
        ("mitred interior", &[0x4121ec528b08911f, 0x0000000000000000, 0x4121ec528b08911f, 0x41505ad81ede379f]),
        (
            "free end",
            &[
                0x410d2fe3d70a3d71,
                0x0000000000000000,
                0x4081179210e6a805,
                0x40af316a920b5909,
                0x410d0f84cc0319f7,
                0x413a848f93c2d47e,
                0x407e8ef1ec79a387,
                0x40abe26ff4956538,
            ],
        ),
        (
            "mitred top",
            &[
                0x41072ac0f5c28f5c,
                0x0000000000000000,
                0x405632e3ff17c223,
                0x408441a33f2c1459,
                0x41069660d125fbfd,
                0x41349c6b8ba5dc57,
                0x40b2333903960cb9,
                0x40e09b8a6cdf5202,
            ],
        ),
        (
            "divided, with a window and a hole",
            &[0x4152c4936b851eb8, 0x41097a94dc9f85c0, 0x414861710210c660, 0x41763f50b848e837, 0x413720190e5efd66, 0x41651a16dd1d1407],
        ),
        ("sloped slab", &[0x4137494a70000002, 0x0000000000000000, 0x4137494a70000002, 0x41653fad86333335]),
    ],
];

#[test]
fn flat_hosts_do_not_change_by_a_bit() {
    let mut changed = String::new();
    for (through, recorded) in [false, true].into_iter().zip(RECORDED) {
        for battered in [false, true] {
            let measured = flat_hosts(battered, through);
            let same = measured.len() == recorded.len() && measured.iter().zip(recorded).all(|((n, b), (name, r))| n == name && b == r);
            if same {
                continue;
            }
            changed += &format!("through: {through}, a battered wall elsewhere: {battered}\n");
            for (name, bits) in &measured {
                let hex: Vec<_> = bits.iter().map(|b| format!("0x{b:016x}")).collect();
                let plain: Vec<_> = bits.iter().map(|b| f64::from_bits(*b)).collect();
                changed += &format!("(\"{name}\", &[{}]), // {plain:?}\n", hex.join(", "));
            }
        }
    }
    assert!(changed.is_empty(), "not as recorded:\n{changed}");
}

fn area_with(s: &mut Session, host: Id, face: &str, outline: Value, depth: Option<f64>, holes: Value) -> Id {
    let params = json!({"host": host, "face": face, "outline": outline, "holes": holes, "depth": depth, "condition": "crust"});
    id_of(&run(s, "survey_area", params))
}

fn area(s: &mut Session, host: Id, face: &str, outline: Value) -> Id {
    area_with(s, host, face, outline, None, json!([]))
}

fn parts(s: &mut Session, host: Id) -> Vec<Id> {
    ids(&run(s, "create_parts", json!({"id": host})))
}

fn measured(s: &Session, id: Id) -> Result<Breakdown, String> {
    let Some(Element::SurveyArea(area)) = s.model.elements.get(id) else { panic!("no survey area {id}") };
    let made = measure(&s.model, area)?;
    let sum = made.shares.iter().map(|share| share.area_mm2).sum::<f64>() + made.uncovered_mm2;
    assert!((sum - made.net_mm2).abs() <= 1e-9 * made.net_mm2.max(1.0), "the shares and what is uncovered make the net: {made:?}");
    Ok(made)
}

/// What the survey area itself says it measures, mm².
fn net_area(s: &Session, id: Id) -> f64 {
    let Some(Element::SurveyArea(area)) = s.model.elements.get(id) else { panic!("no survey area {id}") };
    s.model.survey_resolved(area).net
}

/// Survey `id` measures `net`, shared as `shares` say in order of Part, m²; the rest of it is uncovered.
fn shared(s: &Session, id: Id, net: f64, shares: &[(Id, f64)], what: &str) -> Breakdown {
    let made = measured(s, id).unwrap_or_else(|error| panic!("{what}: {error}"));
    near(made.net_mm2 / 1e6, net, 1e-9, &format!("{what}: the net area"));
    assert_eq!(made.shares.iter().map(|x| x.part).collect::<Vec<_>>(), shares.iter().map(|x| x.0).collect::<Vec<_>>(), "{what}: {made:?}");
    for (got, want) in made.shares.iter().zip(shares) {
        near(got.area_mm2 / 1e6, want.1, 1e-9, &format!("{what}: Part {}", want.0));
    }
    let left = net - shares.iter().map(|x| x.1).sum::<f64>();
    near(made.uncovered_mm2 / 1e6, left, 1e-9, &format!("{what}: what is uncovered"));
    if left.abs() < 1e-9 {
        assert_eq!(made.uncovered_mm2, 0.0, "{what}: covered to the last bit");
    }
    made
}

/// Measuring survey `id`, or cutting `part` by it, ends in a message that says `says`, and changes nothing.
fn refused(s: &mut Session, id: Id, part: Id, says: &str) {
    let before = s.model.clone();
    for (command, params) in [("survey_parts", json!({"id": id})), ("cut_survey_part", json!({"id": id, "part": part}))] {
        let error = s.execute(command, &params).expect_err(&format!("{command} should be refused: {says}")).to_string();
        assert!(error.contains(says), "{command}: {error}, not {says}");
        assert_eq!(*s.model, *before, "a refused {command} changes nothing");
    }
}

/// One square metre of elevation.
fn square() -> Value {
    rect(1000.0, 500.0, 2000.0, 1500.0)
}

#[test]
fn a_battered_wall_shares_its_decay_with_the_plaster() {
    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let slope = 1.01f64.sqrt();
    let outside = area_with(&mut s, w, "exterior", square(), Some(8.0), json!([]));
    let made = shared(&s, outside, slope, &[(of[0], slope)], "the leaning side");
    near(made.shares[0].volume_mm3.unwrap(), slope * 8e6, 1e-3, "8 mm deep, square to the slope");
    near(made.net_mm2, net_area(&s, outside), 1e-6, "as the survey area says");
    let inside = area(&mut s, w, "interior", square());
    shared(&s, inside, 1.0, &[(of[2], 1.0)], "the plumb side");
}

#[test]
fn a_layer_behind_an_excluded_plaster_on_a_slope_counts_nothing() {
    let slope = 1.01f64.sqrt();
    // The second face steps out 200 mm in a hundredth of a millimetre: along that slope the masonry is 20 mm behind the
    // plaster and a thousandth of a millimetre square to it.
    let ledge = 0.5 + 1e-5 * 1f64.hypot(200.0 / 0.01) + 0.49999;
    for (shape, net) in [(json!({"top": 300}), slope), (json!({"profile": [[1000, 0], [1000.01, 200], [3000, 200]]}), ledge)] {
        let mut s = session();
        let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
        let of = parts(&mut s, w);
        let mut params = json!({"id": w, "face": "exterior"});
        params.as_object_mut().unwrap().extend(shape.as_object().unwrap().clone());
        run(&mut s, "batter", params);
        let id = area(&mut s, w, "exterior", square());
        let made = shared_near(&s, id, net, 1e-6);
        assert!(made.uncovered_mm2 == 0.0 && made.shares.len() == 1 && made.shares[0].part == of[0], "{shape}: {made:?}");
        run(&mut s, "part", json!({"id": of[0], "excluded": true}));
        let made = shared_near(&s, id, net, 1e-6);
        assert!(made.shares.is_empty() && made.uncovered_mm2 == made.net_mm2, "{shape}: {made:?}");
    }
}

/// Survey `id`'s breakdown, its net area `net` m² but for `by` of it.
fn shared_near(s: &Session, id: Id, net: f64, by: f64) -> Breakdown {
    let made = measured(s, id).unwrap();
    near(made.net_mm2 / 1e6, net, net * by, "the net area");
    made
}

#[test]
fn a_gap_on_a_slope_is_uncovered_by_its_true_area() {
    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let id = area(&mut s, w, "exterior", square());
    let plane = json!({"point": [1500, 0, 0], "normal": [1, 0, 0]});
    run(&mut s, "divide_parts", json!({"id": of[0], "cuts": [{"cut": {"plane": plane}, "gap": 100}]}));
    let slope = 1.01f64.sqrt();
    let mut pieces = s.model.part_divisions(of[0]);
    pieces.sort_unstable();
    shared(&s, id, slope, &[(pieces[0], 0.45 * slope), (pieces[1], 0.45 * slope)], "either side of the gap");
}

#[test]
fn a_patch_across_a_ridge_sums_its_two_slopes() {
    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    run(
        &mut s,
        "edit_wall_face_shape",
        json!({"id": w, "face": "exterior", "points": [{"at": [2000, 0], "z": 100}, {"at": [2000, 3000], "z": 100}],
               "lines": [{"a": [2000, 0], "b": [2000, 3000]}]}),
    );
    let id = area(&mut s, w, "exterior", rect(1000.0, 500.0, 3000.0, 1500.0));
    let slope = 1.0025f64.sqrt();
    shared(&s, id, 2.0 * slope, &[(of[0], 2.0 * slope)], "the ridge");
    // The window takes the upper half metre of the middle metre.
    run(&mut s, "type", json!({"category": "window", "name": "Square", "width": 1000, "height": 1000, "sill": 1000}));
    run(&mut s, "window", json!({"wall": w, "offset": 2000, "type": "Square"}));
    shared(&s, id, 1.5 * slope, &[(of[0], 1.5 * slope)], "the ridge with a window");
}

#[test]
fn a_bulge_is_shared_facet_by_facet() {
    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    run(&mut s, "add_wall_face_point", json!({"id": w, "face": "exterior", "at": [2000, 1500], "z": 300}));
    let whole = area(&mut s, w, "exterior", rect(0.0, 0.0, 4000.0, 3000.0));
    // Rising 300 in 1500 up or down, 300 in 2000 along: half the elevation each.
    let net = 6.0 * 1.04f64.sqrt() + 6.0 * 1.0225f64.sqrt();
    shared(&s, whole, net, &[(of[0], net)], "the whole side");
    let middle = area(&mut s, w, "exterior", rect(1500.0, 1000.0, 2500.0, 2000.0));
    let net = 0.625 * 1.04f64.sqrt() + 0.375 * 1.0225f64.sqrt();
    shared(&s, middle, net, &[(of[0], net)], "the square about its top");
}

/// 55 points on a 6 m wall's face, up to 25 mm in and out of it.
fn relief() -> Value {
    (1..12)
        .flat_map(|i| (1..6).map(move |j| json!({"at": [i * 500, j * 500], "z": f64::from((i * 7 + j * 13) % 11) * 5.0 - 25.0})))
        .collect()
}

#[test]
fn a_smoothed_face_measures_as_the_survey_area_does() {
    let covered = |s: &Session, id: Id, by: &[Id], what: &str| {
        let made = measured(s, id).unwrap_or_else(|error| panic!("{what}: {error}"));
        let net = net_area(s, id);
        near(made.net_mm2, net, net * 1e-6, what);
        assert_eq!(made.uncovered_mm2, 0.0, "{what}: {made:?}");
        assert_eq!(made.shares.iter().map(|x| x.part).collect::<Vec<_>>(), by, "{what}");
    };
    let points = json!([{"at": [900, 1400], "z": 60}, {"at": [1700, 700], "z": -25}, {"at": [3200, 2600], "z": 35}]);
    for smooth in [true, false] {
        let mut s = session();
        let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
        run(&mut s, "window", json!({"wall": w, "offset": 2600}));
        let of = parts(&mut s, w);
        run(&mut s, "edit_wall_face_shape", json!({"id": w, "face": "exterior", "smooth": smooth, "points": points}));
        let hole = json!([[[500, 1200], [1100, 1300], [900, 1700]]]);
        let id = area_with(&mut s, w, "exterior", rect(100.0, 100.0, 3900.0, 2900.0), None, hole);
        covered(&s, id, &of[..1], &format!("three points, smooth: {smooth}"));
        let inside = area(&mut s, w, "interior", rect(100.0, 100.0, 3900.0, 2900.0));
        covered(&s, inside, &of[2..], "the flat side of it");
        // The other face smoothed too, each side shows its own.
        run(&mut s, "edit_wall_face_shape", json!({"id": w, "face": "interior", "smooth": true, "points": points}));
        covered(&s, id, &of[..1], "both faces shaped, the exterior");
        covered(&s, inside, &of[2..], "both faces shaped, the interior");
    }

    for (smooth, points) in [(true, relief()), (false, relief()), (true, points)] {
        let mut s = session();
        let w = walls(&mut s, json!([[0, 0], [6000, 0]]))[0];
        let of = parts(&mut s, w);
        let what = format!("{} points, smooth: {smooth}", points.as_array().unwrap().len());
        run(&mut s, "edit_wall_face_shape", json!({"id": w, "face": "exterior", "smooth": smooth, "points": points}));
        let id = area(&mut s, w, "exterior", rect(0.0, 0.0, 6000.0, 3000.0));
        covered(&s, id, &of[..1], &what);
        let plane = json!({"point": [3000, 0, 1500], "normal": [1, 0, 0.3]});
        if let Err(error) = s.execute("divide_parts", &json!({"id": of[0], "cuts": [{"cut": {"plane": plane}}]})) {
            // Smoothed through that many points it is more than a division takes; it is measured whole all the same.
            let heavy = smooth && what.starts_with("55") && error.to_string().contains("triangles");
            assert!(heavy, "{what}: only a heavy solid is not divided: {error}");
            continue;
        }
        let mut pieces = s.model.part_divisions(of[0]);
        pieces.sort_unstable();
        covered(&s, id, &pieces, &format!("{what}, the plaster divided"));
    }
}

#[test]
fn the_end_of_a_battered_wall_shows_every_layer() {
    let mut s = session();
    run(
        &mut s,
        "type",
        json!({"category": "wall", "name": "Survey wall", "layers": [
            {"function": "finish", "thickness": 20}, {"function": "structure", "thickness": 445}, {"function": "finish", "thickness": 35}]}),
    );
    let w = ids(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "type": "Survey wall", "height": 3000})))[0];
    let of = parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    for face in ["end", "start"] {
        let id = area(&mut s, w, face, rect(-40.0, 500.0, 485.0, 1500.0));
        // The plaster runs back 0.1 mm a millimetre: of it the survey takes a triangle 10 mm by 100.
        shared(&s, id, 0.525, &[(of[0], 0.0005), (of[1], 0.5045), (of[2], 0.020)], face);
    }
}

#[test]
fn the_top_of_a_battered_wall_is_as_wide_as_its_solid() {
    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let id = area(&mut s, w, "top", rect(1000.0, -250.0, 2000.0, 550.0));
    shared(&s, id, 0.8, &[(of[0], 0.02), (of[1], 0.76), (of[2], 0.02)], "the top");
    let id = area(&mut s, w, "bottom", rect(1000.0, -250.0, 2000.0, 250.0));
    shared(&s, id, 0.5, &[(of[0], 0.02), (of[1], 0.46), (of[2], 0.02)], "the bottom");
}

#[test]
fn a_wall_ending_on_a_battered_face_is_measured_up_to_it() {
    let mut s = session();
    let host = walls(&mut s, json!([[0, 0], [6000, 0]]))[0];
    let branch = walls(&mut s, json!([[3000, 0], [3000, 4000]]))[0];
    let of = parts(&mut s, branch);
    run(&mut s, "batter", json!({"id": host, "face": "exterior", "top": 200}));
    let side = area(&mut s, branch, "exterior", rect(200.0, 0.0, 600.0, 3000.0));
    // It starts where the host's face is, at 250 + v / 15.
    shared(&s, side, 0.75, &[(of[0], 0.75)], "the branch's side");
    let top = area(&mut s, branch, "top", rect(2750.0, 300.0, 3250.0, 1300.0));
    shared(&s, top, 0.425, &[(of[0], 0.017), (of[1], 0.391), (of[2], 0.017)], "the branch's top");

    run(&mut s, "reset_wall_shape", json!({"id": host}));
    let points = json!([{"at": [3100, 1500], "z": 90}, {"at": [1000, 2000], "z": -20}]);
    run(&mut s, "edit_wall_face_shape", json!({"id": host, "face": "exterior", "points": points}));
    let made = measured(&s, side).unwrap();
    near(made.net_mm2, net_area(&s, side), 1e-3, "the branch's side on the relief");
    assert_eq!((made.uncovered_mm2, made.shares.len(), made.shares[0].part), (0.0, 1, of[0]), "{made:?}");
}

/// Two walls square to each other, the first going to the corner from 4 m away, with the first's Parts.
fn mitred(s: &mut Session, kind: &str) -> (Id, Vec<Id>) {
    run(s, "type", json!({"category": "wall", "name": "Plain", "thickness": 500}));
    let points = json!([[0, 0], [4000, 0], [4000, -3000]]);
    let made = ids(&run(s, "wall", json!({"points": points, "type": kind, "height": 3000, "location": "centre"})));
    let of = parts(s, made[0]);
    (made[0], of)
}

#[test]
fn a_battered_mitre_is_measured_past_its_shortened_corner() {
    let mut s = session();
    let (w, of) = mitred(&mut s, "Plain");
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": -300}));
    let id = area(&mut s, w, "exterior", rect(3500.0, 2000.0, 4000.0, 3000.0));
    // The end is at 4250 - 0.1 v.
    let net = 0.4875 * 1.01f64.sqrt();
    shared(&s, id, net, &[(of[0], net)], "up to the corner");
}

#[test]
fn relief_at_a_slid_corner_is_right_or_refused_never_uncovered() {
    for kind in ["Plain", "Historic - 500mm"] {
        for smooth in [false, true] {
            let mut s = session();
            let (w, _) = mitred(&mut s, kind);
            let points = json!([{"at": [4000, 1500], "z": -60}, {"at": [3000, 1500], "z": 20}]);
            run(&mut s, "edit_wall_face_shape", json!({"id": w, "face": "exterior", "smooth": smooth, "points": points}));
            for outline in [rect(2800.0, 300.0, 4000.0, 2700.0), rect(500.0, 1000.0, 1500.0, 2000.0)] {
                let id = area(&mut s, w, "exterior", outline.clone());
                let what = format!("{kind}, smooth: {smooth}, {outline}");
                match measured(&s, id) {
                    Ok(made) => {
                        assert_eq!(made.uncovered_mm2, 0.0, "{what}: {made:?}");
                        let net = net_area(&s, id);
                        near(made.net_mm2, net, net * 1e-6, &what);
                    }
                    Err(error) => assert!(error.contains("does not follow its solid"), "{what}: {error}"),
                }
            }
        }
    }
}

#[test]
fn an_attached_base_under_a_batter_is_refused_not_uncovered() {
    let mut s = session();
    run(&mut s, "type", json!({"category": "floor", "name": "Slab", "layers": [{"function": "structure", "thickness": 200}]}));
    let boundary = json!([[-1000, -1000], [5000, -1000], [5000, 1000], [-1000, 1000]]);
    let floor = id_of(&run(&mut s, "floor", json!({"type": "Slab", "offset": -500, "boundary": boundary})));
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "profile": [[1000, 200]]}));
    run(&mut s, "modify", json!({"id": w, "attach_base": floor}));
    // The solid leans from its lowest point, the face from the wall's base.
    let side = area(&mut s, w, "exterior", rect(1000.0, -300.0, 2000.0, 700.0));
    refused(&mut s, side, of[0], "does not follow its solid");
    let inside = area(&mut s, w, "interior", rect(1000.0, -300.0, 2000.0, 700.0));
    shared(&s, inside, 1.0, &[(of[2], 1.0)], "the flat side stays measurable");
    for (face, outline) in [
        ("end", rect(100.0, 500.0, 400.0, 1500.0)),
        ("top", rect(1000.0, -200.0, 2000.0, 200.0)),
        ("bottom", rect(1000.0, -200.0, 2000.0, 200.0)),
    ] {
        let id = area(&mut s, w, face, outline);
        refused(&mut s, id, of[0], "has a shaped face and is attached to another element");
    }
}

#[test]
fn a_family_void_in_a_battered_wall_comes_out_once() {
    let mut s = session();
    run(
        &mut s,
        "family",
        json!({"name": "Holed", "category": "window", "types": {"A": {}},
        "parameters": [{"name": "Width", "value": 1000}, {"name": "Height", "value": 1500}, {"name": "Sill Height", "value": 900}],
        "forms": [
            {"void": true, "plane": "xz", "profile": [[-500, 0], [500, 0], [500, 1500], [-500, 1500]], "from": -250, "to": 250},
            {"profile": [[-500, -40], [500, -40], [500, 40], [-500, 40]], "from": 0, "to": 40, "material": ""}
        ]}),
    );
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    run(&mut s, "window", json!({"wall": w, "offset": 2000, "family": "Holed"}));
    let of = parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let id = area(&mut s, w, "exterior", rect(0.0, 0.0, 4000.0, 3000.0));
    let net = 10.5 * 1.01f64.sqrt();
    shared(&s, id, net, &[(of[0], net)], "the side less the window");
}

#[test]
fn leaning_curved_and_edited_walls_stay_refused() {
    let mut s = session();
    let slanted = |s: &mut Session, points: Value| {
        ids(&run(s, "wall", json!({"points": points, "type": "Historic - 500mm", "height": 3000, "slant": 10})))[0]
    };
    let leaning = slanted(&mut s, json!([[0, 9000], [4000, 9000]]));
    let upright = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    slanted(&mut s, json!([[4000, 0], [4000, -3000]]));
    let arc = ids(&run(&mut s, "wall", json!({"points": [[0, 20000], [4000, 20000]], "arc": 90, "height": 3000})))[0];
    let edited = walls(&mut s, json!([[0, 30000], [4000, 30000]]))[0];
    let mut cases = Vec::new();
    for (w, face, says) in [
        (leaning, "exterior", "leans"),
        (upright, "exterior", "leans"),
        (arc, "exterior", "curved or changes slope"),
        (arc, "end", "curved or changes slope"),
        (edited, "exterior", "edited profile"),
    ] {
        if s.model.parts_of(w).is_empty() {
            parts(&mut s, w);
        }
        let outline = if face == "end" { rect(50.0, 500.0, 150.0, 1500.0) } else { square() };
        cases.push((area(&mut s, w, face, outline), s.model.parts_of(w)[0], says));
    }
    run(&mut s, "batter", json!({"id": arc, "face": "exterior", "top": 40}));
    let hole = json!([[[0, 0], [4000, 0], [4000, 3000], [0, 3000]], [[1200, 700], [1600, 700], [1600, 1100], [1200, 1100]]]);
    run(&mut s, "modify", json!({"id": edited, "profile": hole}));
    for (id, part, says) in &cases {
        refused(&mut s, *id, *part, says);
    }
    let notes = run(&mut s, "schedule", json!({"starter": "decay-summary"}))["notes"].to_string();
    for (id, _, says) in &cases {
        assert!(notes.contains(&format!("Survey area {id} was skipped")) && notes.contains(says), "{id}, {says}: {notes}");
    }
    // Battered, the upright wall is still joined to the one that leans.
    run(&mut s, "batter", json!({"id": upright, "face": "exterior", "top": 100}));
    refused(&mut s, cases[1].0, cases[1].1, "leans");
}

#[test]
fn the_decay_summary_counts_a_battered_patch() {
    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    area_with(&mut s, w, "exterior", square(), Some(8.0), json!([]));
    let table = run(&mut s, "schedule", json!({"starter": "decay-summary"}));
    let rows = table["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{table}");
    near(rows[0][2].as_f64().unwrap(), 1.01f64.sqrt(), 1e-8, "its area");
    near(rows[0][3].as_f64().unwrap(), 0.008 * 1.01f64.sqrt(), 1e-8, "its volume");
    assert!(!table["notes"].to_string().contains("was skipped"), "{table}");
}

/// 20 mm of plaster, 445 of masonry, 35 of plaster, 4 m by 3 between `from` and `to`; its Parts, exterior first.
fn survey_wall(s: &mut Session, from: Value, to: Value) -> (Id, Vec<Id>) {
    run(
        s,
        "type",
        json!({"category": "wall", "name": "Survey wall", "layers": [
            {"function": "finish", "thickness": 20}, {"function": "structure", "thickness": 445}, {"function": "finish", "thickness": 35}]}),
    );
    let w = ids(&run(s, "wall", json!({"points": [from, to], "type": "Survey wall", "height": 3000})))[0];
    let of = parts(s, w);
    (w, of)
}

/// Why the palette says survey `id` can't cut `part`.
fn reason(s: &Session, id: Id, part: Id) -> Option<String> {
    let Some(Element::SurveyArea(area)) = s.model.elements.get(id) else { panic!("no survey area {id}") };
    cut_reason(&s.model, area, &measure(&s.model, area).unwrap(), part)
}

/// Cutting `part` by survey `id` is refused with `says`, by the command and by the palette, and changes nothing.
fn cut_refused(s: &mut Session, id: Id, part: Id, says: &str) {
    let before = s.model.clone();
    let error = s.execute("cut_survey_part", &json!({"id": id, "part": part})).expect_err(says).to_string();
    assert!(error.contains(says), "{error}, not {says}");
    assert_eq!(*s.model, *before, "a refused cut changes nothing");
    let why = reason(s, id, part).unwrap_or_else(|| panic!("the palette offers a cut the command refuses: {error}"));
    assert!(error.contains(&why), "{error}, not {why}");
}

/// Cut `part` by survey `id`: `inside` and `outside` are what the two pieces hold, m³, and the piece inside then shows the
/// whole of the survey. One undo brings the Part back.
fn cuts(s: &mut Session, id: Id, part: Id, inside: f64, outside: f64, what: &str) {
    assert_eq!(reason(s, id, part), None, "{what}: the palette offers it");
    let (before, net) = (s.model.clone(), measured(s, id).unwrap().net_mm2 / 1e6);
    let made = run(s, "cut_survey_part", json!({"id": id, "part": part}));
    let pieces = made["pieces"].as_array().unwrap();
    assert_eq!(pieces.len(), 2, "{what}: {made}");
    let mut held = [0.0; 2];
    for (piece, (side, want)) in pieces.iter().zip([("inside", inside), ("outside", outside)]) {
        assert!(piece["key"].as_str().unwrap().contains(side), "{what}: {made}");
        let Some(Element::Part(p)) = s.model.elements.get(id_of(piece)) else { panic!("{what}: no piece {piece}") };
        let volume = crate::divide::volume(&s.model.part_solid(p).unwrap()) / 1e9;
        near(volume, want, 1e-8, &format!("{what}: {side}"));
        held[usize::from(side == "outside")] = volume;
    }
    near(held[0] + held[1], inside + outside, 1e-9, &format!("{what}: nothing is lost"));
    shared(s, id, net, &[(id_of(&pieces[0]), net)], what);
    run(s, "undo", json!({}));
    assert_eq!(*s.model, *before, "{what}: one undo");
}

fn depth(s: &mut Session, id: Id, depth: Option<f64>) {
    run(s, "survey_area", json!({"id": id, "depth": depth}));
}

#[test]
fn a_cut_to_depth_on_a_batter_is_square_to_the_slope() {
    let slope = 1.01f64.sqrt();
    // Along x, and turned across the plan.
    for to in [json!([4000, 0]), json!([2400, -3200])] {
        for (face, k, thick) in [("exterior", 0, 20.0), ("interior", 2, 35.0)] {
            let mut s = session();
            let (w, of) = survey_wall(&mut s, json!([0, 0]), to.clone());
            run(&mut s, "batter", json!({"id": w, "face": face, "top": 300}));
            let id = area_with(&mut s, w, face, square(), Some(8.0), json!([]));
            let inside = slope * 0.008;
            cuts(&mut s, id, of[k], inside, 12.0 * thick / 1000.0 - inside, &format!("{face}, to {to}"));
            // Square to its face the plaster is thinner than along the wall's normal, by 0.1 mm in 20.
            depth(&mut s, id, Some(thick / slope + 0.05));
            cut_refused(&mut s, id, of[k], "smaller depth");
            depth(&mut s, id, Some(thick - 0.01 * thick));
            cuts(&mut s, id, of[k], slope * 0.99e-3 * thick, 12e-3 * thick - slope * 0.99e-3 * thick, "nearly through");
        }
    }
}

#[test]
fn a_through_cut_follows_the_outline_over_any_relief() {
    let mut s = session();
    let (w, of) = survey_wall(&mut s, json!([0, 0]), json!([4000, 0]));
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let id = area(&mut s, w, "exterior", square());
    cuts(&mut s, id, of[0], 0.020, 0.220, "a batter");
    run(&mut s, "reset_wall_shape", json!({"id": w}));

    run(
        &mut s,
        "edit_wall_face_shape",
        json!({"id": w, "face": "exterior", "points": [{"at": [2000, 0], "z": 100}, {"at": [2000, 3000], "z": 100}],
               "lines": [{"a": [2000, 0], "b": [2000, 3000]}]}),
    );
    let id = area(&mut s, w, "exterior", rect(1000.0, 500.0, 3000.0, 1500.0));
    cuts(&mut s, id, of[0], 0.040, 0.200, "a ridge");
    run(&mut s, "reset_wall_shape", json!({"id": w}));

    run(&mut s, "add_wall_face_point", json!({"id": w, "face": "exterior", "at": [2000, 1500], "z": 300}));
    let id = area(&mut s, w, "exterior", rect(1500.0, 1000.0, 2500.0, 2000.0));
    cuts(&mut s, id, of[0], 0.020, 0.220, "about the top of a bulge");
    // The plaster at the back is flat, whatever the front does.
    let id = area_with(&mut s, w, "interior", square(), Some(8.0), json!([]));
    cuts(&mut s, id, of[2], 0.008, 0.412, "the flat side, to a depth");
    depth(&mut s, id, None);
    cuts(&mut s, id, of[2], 0.035, 0.385, "the flat side, through");
}

#[test]
fn a_depth_cut_across_facets_needs_a_nearly_flat_patch() {
    let bulge = |z: f64, outline: Value, deep: f64| {
        let mut s = session();
        let (w, of) = survey_wall(&mut s, json!([0, 0]), json!([4000, 0]));
        run(&mut s, "add_wall_face_point", json!({"id": w, "face": "exterior", "at": [2000, 1500], "z": z}));
        let id = area_with(&mut s, w, "exterior", outline, Some(deep), json!([]));
        (s, id, of[0])
    };
    // The square about the top is 0.1979167 of the top's height out of its mean plane there.
    let top = || rect(1500.0, 1000.0, 2500.0, 2000.0);
    let (mut s, id, part) = bulge(300.0, top(), 8.0);
    cut_refused(&mut s, id, part, "departs 59.4 mm");
    let why = reason(&s, id, part).unwrap();
    assert!(!why.contains("  "), "one space between words: {why}");
    let (mut s, id, part) = bulge(3.0, top(), 8.0);
    cut_refused(&mut s, id, part, "departs 0.6 mm");
    let (mut s, id, part) = bulge(3.0, top(), 12.0);
    cuts(&mut s, id, part, 0.012, 0.228, "3 mm high, 12 deep");
    let (mut s, id, part) = bulge(300.0, rect(1800.0, 200.0, 2200.0, 600.0), 8.0);
    let inside = 0.16 * 1.04f64.sqrt() * 0.008;
    cuts(&mut s, id, part, inside, 0.24 - inside, "within one facet");
}

#[test]
fn a_partial_break_through_is_refused_and_real_thickness_allowed() {
    let mut s = session();
    run(&mut s, "type", json!({"category": "wall", "name": "Plain", "thickness": 500}));
    let w = ids(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "type": "Plain", "height": 3000})))[0];
    let of = parts(&mut s, w);
    assert_eq!(of.len(), 1);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let id = area_with(&mut s, w, "exterior", rect(1000.0, 2000.0, 2000.0, 2900.0), Some(600.0), json!([]));
    let inside = 0.9 * 1.01f64.sqrt() * 0.6;
    // 4 m of it, 3 m high and 650 mm thick on average.
    cuts(&mut s, id, of[0], inside, 7.8 - inside, "deeper than the wall's nominal thickness");
    // It is 703.5 mm square to its face at the foot of the patch, and thicker above.
    depth(&mut s, id, Some(720.0));
    cut_refused(&mut s, id, of[0], "reaches through the Part");
    depth(&mut s, id, Some(703.0));
    let inside = 0.9 * 1.01f64.sqrt() * 0.703;
    cuts(&mut s, id, of[0], inside, 7.8 - inside, "just short of the back");
}

#[test]
fn a_cut_on_a_shaped_wall_needs_one_whole_part() {
    let mut s = session();
    let (w, of) = survey_wall(&mut s, json!([0, 0]), json!([4000, 0]));
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let id = area_with(&mut s, w, "exterior", square(), Some(8.0), json!([[[1200, 700], [1600, 700], [1600, 1100]]]));
    cut_refused(&mut s, id, of[0], "single outline without holes");
    let id = area_with(&mut s, w, "exterior", square(), Some(0.005), json!([]));
    cut_refused(&mut s, id, of[0], "at least 0.01 mm");
    cut_refused(&mut s, id, of[1], "does not cover this survey area");
    let end = area(&mut s, w, "end", rect(0.0, 500.0, 480.0, 1500.0));
    cut_refused(&mut s, end, of[1], "one exposed Part");
    depth(&mut s, id, Some(8.0));
    run(&mut s, "type", json!({"category": "window", "name": "Square", "width": 200, "height": 200, "sill": 900}));
    run(&mut s, "window", json!({"wall": w, "offset": 1500, "type": "Square"}));
    cut_refused(&mut s, id, of[0], "crosses an opening or a host edge");
}

#[test]
fn a_hostile_shape_ends_in_a_message() {
    let ring = |centre: (f64, f64), radii: (f64, f64)| -> Value {
        (0..300)
            .map(|i| {
                let angle = std::f64::consts::TAU * f64::from(i) / 300.0;
                let r = if i % 2 == 0 { radii.0 } else { radii.1 };
                json!([centre.0 + r * angle.cos(), centre.1 + r * angle.sin()])
            })
            .collect()
    };
    let close = json!([{"at": [2000, 1500], "z": 0}, {"at": [2001.1, 1500], "z": 200}]);
    let outlines = [ring((3000.0, 1500.0), (1400.0, 1400.0)), ring((3000.0, 1500.0), (1400.0, 1200.0)), rect(0.0, 0.0, 6000.0, 3000.0)];
    for (what, command, shape) in [
        ("2,000 points smoothed", "edit_wall_face_shape", json!({"points": dense(), "smooth": true})),
        ("a batter of 80 degrees", "batter", json!({"angle": 80})),
        ("points 1.1 mm apart", "edit_wall_face_shape", json!({"points": close})),
        ("points 1.1 mm apart, smoothed", "edit_wall_face_shape", json!({"points": close, "smooth": true})),
    ] {
        let mut s = session();
        let w = walls(&mut s, json!([[0, 0], [6000, 0]]))[0];
        let of = parts(&mut s, w);
        let mut params = json!({"id": w, "face": "exterior"});
        params.as_object_mut().unwrap().extend(shape.as_object().unwrap().clone());
        run(&mut s, command, params);
        for (k, outline) in outlines.iter().enumerate() {
            let id = area_with(&mut s, w, "exterior", outline.clone(), Some(8.0), json!([]));
            let made = measured(&s, id).unwrap_or_else(|error| panic!("{what}, outline {k}: {error}"));
            assert!(made.net_mm2 > 0.0 && made.uncovered_mm2 == 0.0, "{what}, outline {k}: {made:?}");
            for deep in [Some(8.0), None] {
                depth(&mut s, id, deep);
                let before = s.model.clone();
                match s.execute("cut_survey_part", &json!({"id": id, "part": of[0]})) {
                    Ok(_) => {
                        // Cut, the same patch is there to measure, on the piece inside.
                        let after = measured(&s, id).unwrap_or_else(|error| panic!("{what}, outline {k}, cut {deep:?}: {error}"));
                        near(after.net_mm2, made.net_mm2, 1e-9 * made.net_mm2, "the patch is the host's, whatever is cut");
                        run(&mut s, "undo", json!({}));
                    }
                    // The engine makes a message of a panic too, and that is no answer.
                    Err(error) => {
                        let error = error.to_string();
                        assert!(!error.is_empty() && !error.contains("internal error"), "{what}, outline {k}: {error}");
                    }
                }
                assert_eq!(*s.model, *before, "{what}, outline {k}: refused, or undone, it is as it was");
            }
        }
    }
}

/// Family `name`, a window of one void `forms` say, 1000 by 1500 over a sill of 900.
fn voided(s: &mut Session, name: &str, void: Value) {
    let solid = json!({"profile": [[-50, -40], [50, -40], [50, 40], [-50, 40]], "from": 0, "to": 40, "material": ""});
    let sizes = json!([{"name": "Width", "value": 1000}, {"name": "Height", "value": 1500}, {"name": "Sill Height", "value": 900}]);
    run(s, "family", json!({"name": name, "category": "window", "types": {"A": {}}, "parameters": sizes, "forms": [void, solid]}));
}

#[test]
fn a_void_smaller_than_its_outline_leaves_the_rest_of_the_face() {
    // The chart takes a void's hull off the face. An L leaves a square of half a metre by one in it, and a splay narrows
    // toward the back, so on neither is the hull what the void cuts.
    let ell = json!({"void": true, "plane": "xz", "from": -900, "to": 900,
                     "profile": [[-500, 0], [500, 0], [500, 500], [0, 500], [0, 1500], [-500, 1500]]});
    let splay = json!({"void": true, "plane": "xy", "profile": [[-300, -900], [300, -900], [600, 900], [-600, 900]],
                       "from": 0, "to": 1500});
    for (name, void) in [("L", ell), ("Splay", splay)] {
        let mut s = session();
        voided(&mut s, name, void);
        let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
        run(&mut s, "window", json!({"wall": w, "offset": 2000, "family": name}));
        let of = parts(&mut s, w);
        run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
        for (face, part) in [("exterior", of[0]), ("interior", of[2])] {
            let what = format!("{name}, {face}");
            let id = area(&mut s, w, face, rect(0.0, 0.0, 4000.0, 3000.0));
            let made = measured(&s, id).unwrap_or_else(|error| panic!("{what}: {error}"));
            let Some(Element::Part(p)) = s.model.elements.get(part) else { panic!("no part {part}") };
            let whole = s.model.part_quantities(p).unwrap().0.unwrap();
            near(made.net_mm2, whole, 1.0, &format!("{what}: the net is what the plaster shows"));
            if name == "L" {
                near(whole / 1e6, if face == "exterior" { 11.0 * 1.01f64.sqrt() } else { 11.0 }, 1e-6, "by hand");
            }
            assert_eq!((made.uncovered_mm2, made.shares.len(), made.shares[0].part), (0.0, 1, part), "{what}: {made:?}");
        }
    }
}

#[test]
fn a_cut_to_depth_may_run_out_at_an_edge_of_the_face() {
    let slope = 1.01f64.sqrt();
    // Square to a slope of one in ten, a cut 8 mm deep that reaches the edge it leans over lacks a wedge 8 by 0.8 mm there.
    let wedge = 8.0 * 0.8 / 2.0 / 1e6;
    let whole = 0.24;
    for (top, outline, area, edge) in [
        (300, rect(1000.0, 2000.0, 2000.0, 3000.0), 1.0, 1.0),
        (300, rect(0.0, 0.0, 4000.0, 3000.0), 12.0, 4.0),
        (300, rect(1000.0, 0.0, 2000.0, 1000.0), 1.0, 0.0),
        (-300, rect(1000.0, 0.0, 2000.0, 1000.0), 1.0, 1.0),
        (-300, rect(1000.0, 2000.0, 2000.0, 3000.0), 1.0, 0.0),
    ] {
        let mut s = session();
        let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
        let of = parts(&mut s, w);
        run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": top}));
        let id = area_with(&mut s, w, "exterior", outline.clone(), Some(8.0), json!([]));
        let inside = area * slope * 0.008 - edge * wedge;
        cuts(&mut s, id, of[0], inside, whole - inside, &format!("top {top}, {outline}"));
    }

    // Up to the sill of a window.
    let mut s = session();
    run(&mut s, "type", json!({"category": "window", "name": "Square", "width": 1000, "height": 1000, "sill": 1000}));
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    run(&mut s, "window", json!({"wall": w, "offset": 1500, "type": "Square"}));
    let of = parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let id = area_with(&mut s, w, "exterior", rect(1000.0, 200.0, 2000.0, 1000.0), Some(8.0), json!([]));
    let inside = 0.8 * slope * 0.008 - wedge;
    cuts(&mut s, id, of[0], inside, 0.22 - inside, "under a sill");

    // Up to a mitred corner, whose cap runs back at 45 degrees. The other face is the one that leans.
    let mut s = session();
    let (w, of) = mitred(&mut s, "Plain");
    run(&mut s, "batter", json!({"id": w, "face": "interior", "top": 100}));
    let id = area_with(&mut s, w, "exterior", rect(3250.0, 500.0, 4250.0, 1500.0), Some(8.0), json!([]));
    let made = measured(&s, id).unwrap();
    assert_eq!(made.uncovered_mm2, 0.0, "{made:?}");
    assert_eq!(reason(&s, id, of[0]), None, "up to a mitre");
    let pieces = run(&mut s, "cut_survey_part", json!({"id": id, "part": of[0]}));
    let Some(Element::Part(p)) = s.model.elements.get(id_of(&pieces["pieces"][0])) else { panic!("{pieces}") };
    near(crate::divide::volume(&s.model.part_solid(p).unwrap()) / 1e9, 0.008 - 32e-6, 1e-8, "up to a mitre");

    // Out at the back as well as at the top is through the Part all the same.
    let mut s = session();
    run(&mut s, "type", json!({"category": "wall", "name": "Plain", "thickness": 500}));
    let w = ids(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "type": "Plain", "height": 3000})))[0];
    let of = parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let id = area_with(&mut s, w, "exterior", rect(1000.0, 2000.0, 2000.0, 3000.0), Some(720.0), json!([]));
    cut_refused(&mut s, id, of[0], "reaches through the Part");
}

#[test]
fn a_folded_cap_counts_once() {
    // Bent, a layer's top and ends may be triangled with a fold: two triangles up and one down over the same place.
    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    run(&mut s, "add_wall_face_point", json!({"id": w, "face": "exterior", "at": [2000, 3000], "z": 200}));
    let id = area(&mut s, w, "top", rect(1000.0, -250.0, 1500.0, 250.0));
    // The outer plaster is 100 mm out and more there.
    shared(&s, id, 0.25, &[(of[1], 0.24), (of[2], 0.01)], "beside the top's highest point");
    let id = area(&mut s, w, "top", rect(0.0, -250.0, 4000.0, 250.0));
    let made = measured(&s, id).unwrap();
    near(made.net_mm2, 2e6, 1e-1, "all along it");
    assert_eq!(made.uncovered_mm2, 0.0, "{made:?}");

    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    run(&mut s, "add_wall_face_point", json!({"id": w, "face": "exterior", "at": [1747, 1554], "z": 100}));
    run(&mut s, "batter", json!({"id": w, "face": "interior", "profile": [[1500, -150]]}));
    let id = area(&mut s, w, "start", rect(50.0, 200.0, 300.0, 1400.0));
    shared(&s, id, 0.3, &[(of[1], 0.3)], "the free end, one face shaped by a point and one by a profile");
    let id = area(&mut s, w, "start", rect(20.0, 200.0, 300.0, 2900.0));
    shared(&s, id, 0.756, &[(of[1], 0.756)], "more of it");

    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [4000, 0]]))[0];
    parts(&mut s, w);
    let points =
        json!([{"at": [0, 900], "z": 80}, {"at": [0, 2100], "z": -20}, {"at": [4000, 1000], "z": 50}, {"at": [1500, 1500], "z": 60}]);
    run(&mut s, "edit_wall_face_shape", json!({"id": w, "face": "exterior", "points": points}));
    run(&mut s, "batter", json!({"id": w, "face": "interior", "profile": [[1200, 60], [2500, -50]]}));
    let id = area(&mut s, w, "start", rect(20.0, 0.0, 450.0, 3000.0));
    let made = measured(&s, id).unwrap();
    near(made.net_mm2, 1.29e6, 1e-1, "both faces bend at the end");
    assert_eq!(made.uncovered_mm2, 0.0, "{made:?}");
}

#[test]
fn an_attached_wall_that_ends_on_a_shaped_face_shows_its_top_and_bottom() {
    for sloped in [false, true] {
        let mut s = session();
        let host = walls(&mut s, json!([[0, 0], [6000, 0]]))[0];
        let branch = walls(&mut s, json!([[3000, 0], [3000, 4000]]))[0];
        let of = parts(&mut s, branch);
        run(&mut s, "type", json!({"category": "floor", "name": "Slab", "layers": [{"function": "structure", "thickness": 200}]}));
        let boundary = json!([[-1000, -1000], [7000, -1000], [7000, 5000], [-1000, 5000]]);
        let floor = id_of(&run(&mut s, "floor", json!({"type": "Slab", "offset": 4200, "boundary": boundary})));
        if sloped {
            let raised = json!([{"at": [7000, 5000], "z": 1500}, {"at": [-1000, 5000], "z": 1500}]);
            run(&mut s, "edit_shape", json!({"id": floor, "points": raised}));
        }
        run(&mut s, "batter", json!({"id": host, "face": "exterior", "top": 200}));
        run(&mut s, "modify", json!({"id": branch, "attach_top": floor}));
        for face in ["top", "bottom"] {
            let id = area(&mut s, branch, face, rect(2850.0, 2000.0, 3150.0, 3000.0));
            if sloped && face == "top" {
                // The end moves level onto the host's face and tilts all of a sloping top with it, out of the plane it was in.
                assert!(measured(&s, id).unwrap_err().contains("does not follow its solid"));
                continue;
            }
            shared(&s, id, 0.3, &[(of[1], 0.3)], &format!("the {face}, sloped: {sloped}"));
        }
        // Where the branch meets the host it is right, or a message says why not: never less than there is.
        let id = area(&mut s, branch, "top", rect(2850.0, 300.0, 3150.0, 1300.0));
        match measured(&s, id) {
            Ok(made) => {
                // The host's face leans on over its own top at the same rate, 1 in 15, up to the branch's: 4000 mm flat,
                // and 4000 + (y + 1000) / 4 under the slope.
                let y = if sloped { (250.0 + 4250.0 / 15.0) / (1.0 - 1.0 / 60.0) } else { 250.0 + 4000.0 / 15.0 };
                let slope = if sloped { 1.0625f64.sqrt() } else { 1.0 };
                near(made.net_mm2, 300.0 * (1300.0 - y) * slope, 1.0, &format!("at the host, sloped: {sloped}"));
                assert_eq!(made.uncovered_mm2, 0.0, "{made:?}");
            }
            Err(error) => assert!(sloped && error.contains("does not follow its solid"), "sloped: {sloped}: {error}"),
        }
    }
}

/// 2,000 points on a 6 m wall's face, up to 5 mm in and out of it.
fn dense() -> Value {
    (0..50)
        .flat_map(|i| (0..40).map(move |j| json!({"at": [60 + i * 118, 37 + j * 74], "z": f64::from((i * 7 + j * 13) % 11) - 5.0})))
        .collect()
}

#[test]
fn a_dense_face_with_windows_and_a_ragged_hole_is_measured() {
    let mut s = session();
    let w = walls(&mut s, json!([[0, 0], [6000, 0]]))[0];
    let of = parts(&mut s, w);
    run(&mut s, "edit_wall_face_shape", json!({"id": w, "face": "exterior", "points": dense(), "smooth": true}));
    run(&mut s, "type", json!({"category": "window", "name": "Tall", "width": 800, "height": 1000, "sill": 1000}));
    for i in 0..4 {
        run(&mut s, "window", json!({"wall": w, "offset": 1000 + i * 1300, "type": "Tall"}));
    }
    let star = |centre: (f64, f64), radii: (f64, f64), n: u32| -> Value {
        (0..n)
            .map(|i| {
                let angle = std::f64::consts::TAU * f64::from(i) / f64::from(n);
                let r = if i % 2 == 0 { radii.0 } else { radii.1 };
                json!([centre.0 + r * angle.cos(), centre.1 + r * angle.sin()])
            })
            .collect()
    };
    let lacunae: Value =
        (0..40).map(|i| star((300.0 + 600.0 * f64::from(i % 10), 400.0 + 700.0 * f64::from(i / 10)), (200.0, 160.0), 40)).collect();
    for (holes, what) in [(json!([star((3000.0, 1500.0), (1450.0, 1160.0), 250)]), "a ragged hole"), (lacunae, "forty lacunae")] {
        let id = area_with(&mut s, w, "exterior", rect(0.0, 0.0, 6000.0, 3000.0), None, holes);
        let made = measured(&s, id).unwrap_or_else(|error| panic!("{what}: {error}"));
        let net = net_area(&s, id);
        near(made.net_mm2, net, net * 1e-6, what);
        assert_eq!((made.uncovered_mm2, made.shares.len(), made.shares[0].part), (0.0, 1, of[0]), "{what}: {made:?}");
    }
}

#[test]
fn many_surveys_on_one_wall_share_its_face_and_its_solids() {
    let fields = |surveys: i32| {
        let mut s = session();
        let w = walls(&mut s, json!([[0, 0], [6000, 0]]))[0];
        parts(&mut s, w);
        run(&mut s, "edit_wall_face_shape", json!({"id": w, "face": "exterior", "points": relief(), "smooth": true}));
        for i in 0..surveys {
            let u = 200.0 + 150.0 * f64::from(i);
            area(&mut s, w, "exterior", rect(u, 1000.0, u + 100.0, 1100.0));
        }
        let before = crate::walls::shape::fields_made();
        let table = run(&mut s, "schedule", json!({"starter": "decay-summary"}));
        assert!(table["rows"][0].as_array().unwrap().contains(&json!(f64::from(surveys))), "all of them counted: {table}");
        crate::walls::shape::fields_made() - before
    };
    let (one, many) = (fields(1), fields(20));
    assert_eq!(one, many, "the surveyed points are fitted once for the wall, not for each survey");
    assert!(one <= 4, "{one} times for one survey");
}

#[test]
fn points_beside_a_join_free_the_rest_of_a_surveyed_face() {
    let mut s = session();
    walls(&mut s, json!([[0, 0], [6000, 0]]));
    let w = walls(&mut s, json!([[2000, 0], [3000, 3000]]))[0];
    let of = parts(&mut s, w);
    let point = |s: &mut Session, u: f64, v: f64, z: f64| {
        run(s, "add_wall_face_point", json!({"id": w, "face": "exterior", "at": [u, v], "z": z}));
    };
    point(&mut s, 1500.0, 1500.0, 40.0);
    let id = area(&mut s, w, "exterior", rect(1300.0, 500.0, 1700.0, 1500.0));
    // The facets run from the one point to the end that slides along the other wall.
    assert!(measured(&s, id).unwrap_err().contains("does not follow its solid"));
    for (v, z) in [(0.0, 0.0), (1500.0, 40.0 / 3.0), (3000.0, 0.0)] {
        point(&mut s, 500.0, v, z);
    }
    let made = measured(&s, id).unwrap();
    near(made.net_mm2, net_area(&s, id), 1e-1, "the same face, its facets ending at the new points");
    assert_eq!((made.uncovered_mm2, made.shares.len(), made.shares[0].part), (0.0, 1, of[0]), "{made:?}");
}
