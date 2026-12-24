//! Surveys on walls whose faces a batter or a survey reshaped: the chart of a battered face follows its slope, and what a
//! flat host measures stays the same to the last bit.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::face::{Chart, FaceId, Surface};
use crate::geom::P2;
use crate::model::{Element, Id};
use crate::survey_area::parts::{Breakdown, measure};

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
