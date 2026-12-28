//! Faces of placed adaptive components' forms and their sections ([`super::faces`]): the names a project saves, what they find
//! as the family and the project change, and what they refuse.
use super::faces::{self, Edge, FaceError, FaceId, FaceRef, Side};
use super::*;
use crate::engine::Session;
use crate::ids::Guid;
use crate::model::{Element, Model};
use serde_json::{Value, json};

fn curve(id: &str) -> FaceId {
    FaceId::Side(Side { side: id.into(), between: None, along: None })
}

fn segment(id: &str, a: &str, b: &str) -> FaceId {
    FaceId::Side(Side { side: id.into(), between: Some([a.into(), b.into()]), along: None })
}

/// Edge `edge` of loaded profile `profile`, by its place through the profile's loops.
fn edge(profile: &str, edge: usize) -> FaceId {
    FaceId::Edge(Edge { edge, profile: Some(profile.into()), along: None })
}

/// Side `name` along curve `path` of a sweep's path.
fn along(name: FaceId, path: &str) -> FaceId {
    match name {
        FaceId::Side(s) => FaceId::Side(Side { along: Some(path.into()), ..s }),
        FaceId::Edge(e) => FaceId::Edge(Edge { along: Some(path.into()), ..e }),
        other => other,
    }
}

#[test]
fn a_face_reference_is_saved_as_the_instance_the_form_and_the_faces_name() {
    let instance = Guid::new();
    let cases = [
        (FaceId::Start, json!("start")),
        (FaceId::End, json!("end")),
        (FaceId::All, json!("all")),
        (curve("line2"), json!({"side": "line2"})),
        (segment("poly1", "point2", "point3"), json!({"side": "poly1", "between": ["point2", "point3"]})),
        (along(curve("x0"), "rail2"), json!({"side": "x0", "along": "rail2"})),
        (edge("IPE 100", 3), json!({"edge": 3, "profile": "IPE 100"})),
        (along(edge("IPE 100", 3), "rail2"), json!({"edge": 3, "profile": "IPE 100", "along": "rail2"})),
        (FaceId::Edge(Edge { edge: 3, profile: None, along: None }), json!({"edge": 3})),
    ];
    for (face, saved) in cases {
        let r = FaceRef { instance, form: "loft1".into(), face: face.clone() };
        let written = serde_json::to_value(&r).unwrap();
        assert_eq!(written, json!({"instance": instance.to_string(), "form": "loft1", "face": saved}));
        let read: FaceRef = serde_json::from_value(written).unwrap();
        assert_eq!(read, r);
    }
}

#[test]
fn a_face_is_named_in_the_words_and_shapes_of_a_normal_familys_form_faces() {
    use crate::family::FormFace;
    let (line, path) = (Guid::new(), Guid::new());
    let cases = [
        (FormFace::Start, FaceId::Start),
        (FormFace::End, FaceId::End),
        (FormFace::All, FaceId::All),
        (FormFace::side(line), curve(&line.to_string())),
        (FormFace::Side { line, along: Some(path) }, along(curve(&line.to_string()), &path.to_string())),
        (FormFace::Edge(3), FaceId::Edge(Edge { edge: 3, profile: None, along: None })),
    ];
    for (formface, name) in cases {
        let saved = serde_json::to_value(&formface).unwrap();
        assert_eq!(serde_json::from_value::<FaceId>(saved.clone()).unwrap(), name, "{saved}");
        assert_eq!(serde_json::to_value(&name).unwrap(), saved);
    }
}

#[test]
fn a_misspelt_face_name_is_refused_when_read() {
    let instance = Guid::new().to_string();
    for bad in [
        json!({"instance": instance, "form": "f", "face": "bottom"}),
        json!({"instance": instance, "form": "f", "face": "base"}),
        json!({"instance": instance, "form": "f", "face": {"side": {"curve": "l"}}}),
        json!({"instance": instance, "form": "f", "face": {"side": "l", "betwen": ["a", "b"]}}),
        json!({"instance": instance, "form": "f", "face": {"side": "l", "between": ["a"]}}),
        json!({"instance": instance, "form": "f", "face": {"edge": -1}}),
        json!({"instance": instance, "form": "f", "face": {"edge": 1, "side": "l"}}),
        json!({"instance": instance, "form": "f", "face": {"profile": "P", "along": "r"}}),
        json!({"instance": instance, "form": "f", "face": "start", "extra": 1}),
    ] {
        assert!(serde_json::from_value::<FaceRef>(bad.clone()).is_err(), "{bad} was read");
    }
}

#[test]
fn errors_say_plainly_whether_a_face_is_missing_or_ambiguous() {
    let missing = FaceError::Missing { reason: "form `loft1` is gone".into() };
    assert!(missing.is_missing() && !missing.is_ambiguous());
    assert_eq!(missing.to_string(), "The face is missing: form `loft1` is gone");
    let ambiguous = FaceError::Ambiguous { reason: "two".into(), candidates: vec![curve("a")] };
    assert!(ambiguous.is_ambiguous() && !ambiguous.is_missing());
    assert_eq!(serde_json::to_value(&missing).unwrap(), json!({"error": "missing", "reason": "form `loft1` is gone"}));
}

// The families the tests below place, each node by an id of its own.

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn node(id: &str, operation: Operation) -> Node {
    Node { id: id.into(), name: String::new(), operation, appearance: Appearance::default() }
}

/// A reference point at `at`; raised by the length parameter `height` when one is named.
fn point(id: &str, at: P3, height: Option<&str>) -> Node {
    let mut transform = Transform::default();
    if let Some(h) = height {
        transform.offset[2] = Expr::Formula(h.into());
    }
    node(id, Operation::Point { host: Host::World { frame: Frame::at(at), plane: None }, transform })
}

fn line(id: &str, a: &str, b: &str) -> Node {
    node(id, Operation::Line { a: a.into(), b: b.into() })
}

fn chain(ids: &[&str]) -> Chain {
    Chain(ids.iter().map(|s| s.to_string()).collect())
}

fn family(nodes: Vec<Node>) -> Definition {
    Definition { nodes, ..Definition::default() }
}

/// Loads `definition` as family `name`, with an instance length parameter `Height` of [`H`].
fn load(s: &mut Session, name: &str, definition: &Definition) {
    run(
        s,
        "family",
        json!({"name": name, "types": {"A": {}}, "adaptive": definition,
               "parameters": [{"name": "Height", "kind": "length", "instance": true, "value": H}]}),
    );
}

/// Places family `name` at `at` (mirrored if `mirrored`) and gives its GUID.
fn place(s: &mut Session, name: &str, at: [f64; 2], mirrored: bool) -> Guid {
    place_turned(s, name, at, 0., mirrored)
}

/// Places family `name` at `at`, turned `angle` degrees counter-clockwise (mirrored across its own x first if `mirrored`), and
/// gives its GUID.
fn place_turned(s: &mut Session, name: &str, at: [f64; 2], angle: f64, mirrored: bool) -> Guid {
    let id = run(s, "component", json!({"family": name, "at": at, "angle": angle, "mirrored": mirrored}))["id"].as_u64().unwrap();
    s.model.elements.guid(id).unwrap()
}

fn close(a: P3, b: P3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
}

fn at(f: &faces::Face, u: f64, v: f64) -> faces::FacePoint {
    f.at(u, v).unwrap_or_else(|e| panic!("({u}, {v}) on {:?}: {e}", f.reference.face))
}

/// Half the square's side, the octagon's radius and the blend's height, mm.
const S: f64 = 2000.;
const R: f64 = 1500.;
const H: f64 = 3000.;

/// The square's corners, counter-clockwise from the south-west.
fn square_points() -> Vec<(&'static str, P3)> {
    vec![("p0", [-S, -S, 0.]), ("p1", [S, -S, 0.]), ("p2", [S, S, 0.]), ("p3", [-S, S, 0.])]
}

const SQUARE: [(&str, &str, &str); 4] = [("l0", "p0", "p1"), ("l1", "p1", "p2"), ("l2", "p2", "p3"), ("l3", "p3", "p0")];

/// The octagon's corner `k`, counter-clockwise from the south-west as the square's are, at height `z`.
fn octagon(k: usize, z: f64) -> P3 {
    let a = (225. + 45. * k as f64).to_radians();
    [R * a.cos(), R * a.sin(), z]
}

/// The blend: the square of lines `square` (between `points`) at the base, lofted (`blend`) to an octagon of eight lines
/// `o0`..`o7` (points `q0`..`q7`) raised by `Height`, both profiles walked from the curves named first.
fn blend_with(points: &[(&str, P3)], square: &[(&str, &str, &str)], octagon_from: usize) -> Definition {
    let mut nodes: Vec<Node> = points.iter().map(|(id, p)| point(id, *p, None)).collect();
    nodes.extend(square.iter().map(|(id, a, b)| line(id, a, b)));
    nodes.extend((0..8).map(|k| point(&format!("q{k}"), octagon(k, 0.), Some("Height"))));
    nodes.extend((0..8).map(|k| line(&format!("o{k}"), &format!("q{k}"), &format!("q{}", (k + 1) % 8))));
    let first: Vec<&str> = square.iter().map(|(id, _, _)| *id).collect();
    let second: Vec<String> = (0..8).map(|k| format!("o{}", (k + octagon_from) % 8)).collect();
    nodes.push(node("blend", Operation::Loft { profiles: vec![chain(&first), Chain(second)] }));
    family(nodes)
}

fn blend() -> Definition {
    blend_with(&square_points(), &SQUARE, 0)
}

fn blend_project() -> (Session, Guid) {
    let mut s = Session::new();
    load(&mut s, "Blend", &blend());
    let g = place(&mut s, "Blend", [10000., 5000.], false);
    (s, g)
}

const AT: P3 = [10000., 5000., 0.];

fn side_of(g: Guid, curve_id: &str) -> FaceRef {
    FaceRef { instance: g, form: "blend".into(), face: curve(curve_id) }
}

#[test]
fn a_loft_from_a_square_to_an_octagon_cut_at_mid_height_is_one_closed_loop() {
    let (s, g) = blend_project();
    let cut = faces::section(&s.model, g, H / 2.).unwrap();
    assert_eq!(cut.regions.len(), 1, "{cut:?}");
    let region = &cut.regions[0];
    assert!(region.holes.is_empty());
    // Each strip of the loft is two triangles, split from the square's point to the octagon's next corner: halfway up, the
    // cut runs through the middles of the strip's two edges up and of that diagonal.
    let square = |i: usize| -> P3 {
        let (a, b) = (square_points()[(i / 2) % 4].1, square_points()[(i / 2 + 1) % 4].1);
        if i.is_multiple_of(2) { a } else { mul(add(a, b), 0.5) }
    };
    let middle = |a: P3, b: P3| crate::geom::P2((a[0] + b[0]) / 2. + AT[0], (a[1] + b[1]) / 2. + AT[1]);
    let expected: Vec<crate::geom::P2> =
        (0..8).flat_map(|i| [middle(square(i), octagon(i, H)), middle(square(i), octagon(i + 1, H))]).collect();
    assert_eq!(region.outer.len(), 16, "{:?}", region.outer);
    let start = region.outer.iter().position(|p| p.dist(expected[0]) < 1e-6).expect("the cut passes the first corner's middle");
    for (k, e) in expected.iter().enumerate() {
        let p = region.outer[(start + k) % 16];
        assert!(p.dist(*e) < 1e-6, "point {k}: {p:?}, not {e:?}");
    }
    assert!(crate::geom::area(&region.outer) > 0., "counter-clockwise");
    // At the base, the footprint: the square; at the very top, nothing stands.
    let base = faces::section(&s.model, g, 0.).unwrap();
    assert_eq!(base.regions.len(), 1);
    let corners: Vec<crate::geom::P2> = square_points().iter().map(|(_, p)| crate::geom::P2(p[0] + AT[0], p[1] + AT[1])).collect();
    assert_eq!(base.regions[0].outer.len(), 4, "{:?}", base.regions[0].outer);
    assert!(corners.iter().all(|c| base.regions[0].outer.iter().any(|p| p.dist(*c) < 1e-6)));
    assert!(faces::section(&s.model, g, H).unwrap().regions.is_empty());
    assert!(faces::section(&s.model, g, -1.).unwrap().regions.is_empty());
}

#[test]
fn a_reference_to_a_side_of_the_square_resolves_and_follows_a_change_of_height() {
    let (mut s, g) = blend_project();
    let r = side_of(g, "l1");
    let f = faces::face(&s.model, &r).unwrap();
    // u along l1, from p1 to p2 as it runs; v from the square up to the octagon.
    assert!(close(at(&f, 0., 0.).point, add([S, -S, 0.], AT)));
    assert!(close(at(&f, 0.5, 0.).point, add([S, 0., 0.], AT)));
    assert!(close(at(&f, 1., 0.).point, add([S, S, 0.], AT)));
    assert!(close(at(&f, 0., 1.).point, add(octagon(2, H), AT)));
    assert!(close(at(&f, 1., 1.).point, add(octagon(4, H), AT)));
    let p = at(&f, 0.5, 0.5);
    assert!(p.normal[0] > 0.9, "out of the solid, to the east: {:?}", p.normal);
    assert!(p.along[1] > 0.9, "u runs north along l1: {:?}", p.along);
    assert_eq!(f.loops.len(), 1);
    assert_eq!(f.loops[0].len(), 6, "{:?}", f.loops);
    // Taller, the same side, moved.
    let id = s.model.elements.id(g).unwrap();
    run(&mut s, "modify", json!({"id": id, "params": {"Height": 4000}}));
    let f = faces::face(&s.model, &r).unwrap();
    assert!(close(at(&f, 0., 0.).point, add([S, -S, 0.], AT)));
    assert!(close(at(&f, 0., 1.).point, add(octagon(2, 4000.), AT)));
    assert_eq!(
        faces::faces(&s.model, g, "blend").unwrap(),
        vec![FaceId::Start, FaceId::End, curve("l0"), curve("l1"), curve("l2"), curve("l3")],
        "four sides, by the square's lines"
    );
}

#[test]
fn a_reference_still_resolves_after_the_project_is_saved_and_read_again() {
    let (s, g) = blend_project();
    let r = side_of(g, "l2");
    let saved = serde_json::to_string(&r).unwrap();
    let (back, _) = Model::read(&serde_json::to_string(&*s.model).unwrap()).unwrap();
    let again: FaceRef = serde_json::from_str(&saved).unwrap();
    let (a, b) = (faces::face(&s.model, &r).unwrap(), faces::face(&back, &again).unwrap());
    assert_eq!(a.loops, b.loops);
    assert!(close(at(&a, 0.3, 0.6).point, at(&b, 0.3, 0.6).point));
}

#[test]
fn a_side_keeps_its_name_when_the_profile_is_reordered_or_another_side_split_and_is_missing_when_it_is_split_itself() {
    let (mut s, g) = blend_project();
    let r = side_of(g, "l1");
    let ends_of = |s: &Session| {
        let f = faces::face(&s.model, &r).unwrap();
        (at(&f, 0., 0.).point, at(&f, 1., 0.).point)
    };
    let p1p2 = (add([S, -S, 0.], AT), add([S, S, 0.], AT));
    // The square walked from l2, the octagon from its corner over p2's.
    let reordered = [SQUARE[2], SQUARE[3], SQUARE[0], SQUARE[1]];
    load(&mut s, "Blend", &blend_with(&square_points(), &reordered, 4));
    let (a, b) = ends_of(&s);
    assert!(close(a, p1p2.0) && close(b, p1p2.1));
    // A point put into the side before it: l0 split in two.
    let mut points = square_points();
    points.push(("pm", [0., -S, 0.]));
    let before = [("l0a", "p0", "pm"), ("l0b", "pm", "p1"), SQUARE[1], SQUARE[2], SQUARE[3]];
    load(&mut s, "Blend", &blend_with(&points, &before, 0));
    let (a, b) = ends_of(&s);
    assert!(close(a, p1p2.0) && close(b, p1p2.1));
    // l1 itself split: no side of that name now, and its halves are sides of their own.
    let mut points = square_points();
    points.push(("pn", [S, 0., 0.]));
    let split = [SQUARE[0], ("l1a", "p1", "pn"), ("l1b", "pn", "p2"), SQUARE[2], SQUARE[3]];
    load(&mut s, "Blend", &blend_with(&points, &split, 0));
    let e = faces::face(&s.model, &r).unwrap_err();
    assert!(e.is_missing(), "{e}");
    assert!(e.to_string().contains("l1"), "{e}");
    let half = faces::face(&s.model, &side_of(g, "l1a")).unwrap();
    assert!(close(at(&half, 0., 0.).point, p1p2.0));
    assert!(close(at(&half, 1., 0.).point, add([S, 0., 0.], AT)));
}

#[test]
fn each_placement_resolves_its_own_face_by_its_own_guid() {
    let (mut s, g) = blend_project();
    let other = place(&mut s, "Blend", [-20000., 0.], false);
    let (a, b) = (faces::face(&s.model, &side_of(g, "l3")).unwrap(), faces::face(&s.model, &side_of(other, "l3")).unwrap());
    for (u, v) in [(0., 0.), (0.25, 0.75), (1., 1.)] {
        assert!(close(at(&b, u, v).point, add(at(&a, u, v).point, [-30000., -5000., 0.])));
    }
    assert_eq!(b.reference.instance, other);
}

#[test]
fn a_removed_form_is_missing() {
    let (mut s, g) = blend_project();
    let mut d = blend();
    d.nodes.retain(|n| n.id != "blend");
    load(&mut s, "Blend", &d);
    let e = faces::face(&s.model, &side_of(g, "l1")).unwrap_err();
    assert!(e.is_missing(), "{e}");
    assert!(faces::section(&s.model, g, H / 2.).unwrap().regions.is_empty());
}

/// A revolve (`turn`) about the line `axis` (from `a0` at the origin up to `a1`) from `start` to `end` degrees: of a rectangle
/// beside the axis (`e0`..`e3`, closed) or of three of its sides (open).
fn revolve_family(start: f64, end: f64, closed: bool) -> Definition {
    let mut nodes = vec![point("a0", [0., 0., 0.], None), point("a1", [0., 0., 1000.], None), line("axis", "a0", "a1")];
    let corners = [[500., 0., 0.], [1000., 0., 0.], [1000., 0., 1000.], [500., 0., 1000.]];
    nodes.extend(corners.iter().enumerate().map(|(k, p)| point(&format!("r{k}"), *p, None)));
    let edges = if closed { 4 } else { 3 };
    nodes.extend((0..edges).map(|k| line(&format!("e{k}"), &format!("r{k}"), &format!("r{}", (k + 1) % 4))));
    let profile: Vec<String> = (0..edges).map(|k| format!("e{k}")).collect();
    nodes.push(node(
        "turn",
        Operation::Revolve { profile: Chain(profile), axis: "axis".into(), start: Expr::Number(start), end: Expr::Number(end) },
    ));
    family(nodes)
}

/// A cone: a triangle with one side along the axis, turned all the way round.
fn cone_family() -> Definition {
    family(vec![
        point("a0", [0., 0., 0.], None),
        point("a1", [0., 0., 1000.], None),
        point("c1", [500., 0., 0.], None),
        line("axis", "a0", "a1"),
        line("t0", "a0", "c1"),
        line("t1", "c1", "a1"),
        line("t2", "a1", "a0"),
        node(
            "turn",
            Operation::Revolve {
                profile: chain(&["t0", "t1", "t2"]),
                axis: "axis".into(),
                start: Expr::Number(0.),
                end: Expr::Number(360.),
            },
        ),
    ])
}

#[test]
fn a_revolve_has_a_start_and_an_end_part_of_the_way_round_and_its_sides_alone_all_the_way_round() {
    let mut s = Session::new();
    load(&mut s, "Part", &revolve_family(0., 90., true));
    load(&mut s, "Whole", &revolve_family(0., 360., true));
    load(&mut s, "Open", &revolve_family(0., 90., false));
    load(&mut s, "Cone", &cone_family());
    let part = place(&mut s, "Part", [0., 0.], false);
    let whole = place(&mut s, "Whole", [5000., 0.], false);
    let open = place(&mut s, "Open", [10000., 0.], false);
    let cone = place(&mut s, "Cone", [15000., 0.], false);
    let sides: Vec<FaceId> = (0..4).map(|k| curve(&format!("e{k}"))).collect();
    let with_ends: Vec<FaceId> = [FaceId::Start, FaceId::End].into_iter().chain(sides.iter().cloned()).collect();
    assert_eq!(faces::faces(&s.model, part, "turn").unwrap(), with_ends);
    assert_eq!(faces::faces(&s.model, whole, "turn").unwrap(), sides);
    assert_eq!(faces::faces(&s.model, open, "turn").unwrap(), sides[..3].to_vec());
    assert_eq!(faces::faces(&s.model, cone, "turn").unwrap(), vec![curve("t0"), curve("t1")]);
    for (g, face) in [(whole, FaceId::Start), (open, FaceId::End), (cone, curve("t2"))] {
        let e = faces::face(&s.model, &FaceRef { instance: g, form: "turn".into(), face }).unwrap_err();
        assert!(e.is_missing(), "{e}");
    }
    // Turned right-handed about the axis from where the profile is drawn (on the x axis) towards y: the start looks back
    // to the south, the end, a quarter turn on, to the west.
    let end = |face: FaceId| faces::face(&s.model, &FaceRef { instance: part, form: "turn".into(), face }).unwrap();
    let (start, finish) = (end(FaceId::Start), end(FaceId::End));
    assert!(close(at(&start, 0.5, 0.5).normal, [0., -1., 0.]), "{:?}", at(&start, 0.5, 0.5));
    assert!(close(at(&start, 0.5, 0.5).point, [750., 0., 500.]));
    assert!(close(at(&finish, 0.5, 0.5).normal, [-1., 0., 0.]), "{:?}", at(&finish, 0.5, 0.5));
    // The outer side, all the way round: two loops, its circles at the bottom and the top.
    let outer = faces::face(&s.model, &FaceRef { instance: whole, form: "turn".into(), face: curve("e1") }).unwrap();
    assert_eq!(outer.loops.len(), 2, "{:?}", outer.loops);
    let p = at(&outer, 0.5, 0.);
    assert!(close(p.point, [6000., 0., 500.]), "{p:?}");
    assert!(p.normal[0] > 0.99, "out, across the facet next to it: {p:?}");
}

/// A box: a rectangle 1000 by 800 of four lines `k0`..`k3`, counter-clockwise from the origin, extruded 500 up (`box`).
fn box_family() -> Definition {
    let corners = [[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.], [0., 800., 0.]];
    let mut nodes: Vec<Node> = corners.iter().enumerate().map(|(k, p)| point(&format!("b{k}"), *p, None)).collect();
    nodes.extend((0..4).map(|k| line(&format!("k{k}"), &format!("b{k}"), &format!("b{}", (k + 1) % 4))));
    nodes.push(node(
        "box",
        Operation::Extrude { chain: chain(&["k0", "k1", "k2", "k3"]), distance: Expr::Number(500.), direction: Some([0., 0., 1.]) },
    ));
    family(nodes)
}

#[test]
fn a_box_extrusion_has_points_and_outward_normals_on_its_base_top_and_sides() {
    let mut s = Session::new();
    load(&mut s, "Box", &box_family());
    let g = place(&mut s, "Box", [100., 200.], false);
    let o = [100., 200., 0.];
    assert_eq!(
        faces::faces(&s.model, g, "box").unwrap(),
        vec![FaceId::Start, FaceId::End, curve("k0"), curve("k1"), curve("k2"), curve("k3")]
    );
    let face = |face: FaceId| faces::face(&s.model, &FaceRef { instance: g, form: "box".into(), face }).unwrap();
    let cases = [
        (FaceId::Start, [250., 400., 0.], [0., 0., -1.]),
        (FaceId::End, [250., 400., 500.], [0., 0., 1.]),
        (curve("k0"), [250., 0., 250.], [0., -1., 0.]),
        (curve("k1"), [1000., 200., 250.], [1., 0., 0.]),
        (curve("k2"), [750., 800., 250.], [0., 1., 0.]),
        (curve("k3"), [0., 600., 250.], [-1., 0., 0.]),
    ];
    for (name, point, normal) in cases {
        let p = at(&face(name.clone()), 0.25, 0.5);
        assert!(close(p.point, add(point, o)), "{name:?}: {p:?}");
        assert!(close(p.normal, normal), "{name:?}: {p:?}");
        assert!(dot(p.along, p.normal).abs() < 1e-9 && (norm(p.along) - 1.).abs() < 1e-9, "{name:?}: {p:?}");
    }
    // Its rectangle, 1000 by 800 from the base's corner.
    let base = face(FaceId::Start);
    assert_eq!(base.loops.len(), 1);
    assert_eq!(base.loops[0].len(), 4);
    // A line named by its own two points, either way round, is its side.
    let p = at(&face(segment("k1", "b2", "b1")), 0.5, 0.5);
    assert!(close(p.normal, [1., 0., 0.]), "{p:?}");
    // Mirrored, each face is where the mirror puts it and still looks out of the solid.
    let m = place(&mut s, "Box", [0., 0.], true);
    let p = at(&faces::face(&s.model, &FaceRef { instance: m, form: "box".into(), face: curve("k0") }).unwrap(), 0.25, 0.5);
    assert!(close(p.point, [250., 0., 250.]) && close(p.normal, [0., 1., 0.]), "{p:?}");
    let p = at(&faces::face(&s.model, &FaceRef { instance: m, form: "box".into(), face: FaceId::End }).unwrap(), 0.5, 0.5);
    assert!(close(p.normal, [0., 0., 1.]), "{p:?}");
}

#[test]
fn a_polyline_names_each_segment_by_its_points_and_its_own_name_alone_is_ambiguous() {
    let mut d = box_family();
    d.nodes.retain(|n| !n.id.starts_with('k') && n.id != "box");
    d.nodes.push(node("rim", Operation::Polyline { points: (0..4).map(|k| format!("b{k}")).collect(), closed: true }));
    d.nodes.push(node("box", Operation::Extrude { chain: chain(&["rim"]), distance: Expr::Number(500.), direction: Some([0., 0., 1.]) }));
    let mut s = Session::new();
    load(&mut s, "Slab", &d);
    let g = place(&mut s, "Slab", [0., 0.], false);
    let names = faces::faces(&s.model, g, "box").unwrap();
    assert_eq!(
        names[2..],
        [segment("rim", "b0", "b1"), segment("rim", "b1", "b2"), segment("rim", "b2", "b3"), segment("rim", "b3", "b0")]
    );
    let e = faces::face(&s.model, &FaceRef { instance: g, form: "box".into(), face: curve("rim") }).unwrap_err();
    match &e {
        FaceError::Ambiguous { candidates, .. } => assert_eq!(candidates.len(), 4, "{e}"),
        other => panic!("not ambiguous: {other}"),
    }
    // Either way round.
    let f = faces::face(&s.model, &FaceRef { instance: g, form: "box".into(), face: segment("rim", "b2", "b1") }).unwrap();
    assert!(close(at(&f, 0.5, 0.5).normal, [1., 0., 0.]));
}

/// A column (`column`): a section of four lines `x0`..`x3` drawn at the foot of a rail 3000 up, counter-clockwise from its
/// south-west corner (`d0`, at x -200 and y -100) round a rectangle 400 by 200, swept up the rail.
fn column_family() -> Definition {
    let mut column = family(vec![point("c0", [0., 0., 0.], None), point("c1", [0., 0., 3000.], None), line("rail", "c0", "c1")]);
    let corners = [[-200., -100., 0.], [200., -100., 0.], [200., 100., 0.], [-200., 100., 0.]];
    column.nodes.extend(corners.iter().enumerate().map(|(k, p)| point(&format!("d{k}"), *p, None)));
    column.nodes.extend((0..4).map(|k| line(&format!("x{k}"), &format!("d{k}"), &format!("d{}", (k + 1) % 4))));
    column.nodes.push(node(
        "column",
        Operation::Sweep { path: chain(&["rail"]), profile: String::new(), section: Some(chain(&["x0", "x1", "x2", "x3"])) },
    ));
    column
}

/// Sweeps of loaded profiles: `beam`, a rectangle `R` along an L (`path`, a polyline g0, g1, g2); `tube`, a square with a
/// square hole (`Tube`) round a closed square (`loop`, g0 to g3, 2000 a side, counter-clockwise from the origin); and `pipe`, the
/// same two loops loaded hole first (`Holed`), round it too.
fn beam_family() -> Definition {
    let mut beam = family(vec![
        point("g0", [0., 0., 0.], None),
        point("g1", [2000., 0., 0.], None),
        point("g2", [2000., 2000., 0.], None),
        point("g3", [0., 2000., 0.], None),
    ]);
    beam.nodes.push(node("path", Operation::Polyline { points: vec!["g0".into(), "g1".into(), "g2".into()], closed: false }));
    beam.nodes.push(node("loop", Operation::Polyline { points: (0..4).map(|k| format!("g{k}")).collect(), closed: true }));
    beam.nodes.push(node("beam", Operation::Sweep { path: chain(&["path"]), profile: "R".into(), section: None }));
    beam.nodes.push(node("tube", Operation::Sweep { path: chain(&["loop"]), profile: "Tube".into(), section: None }));
    beam.nodes.push(node("pipe", Operation::Sweep { path: chain(&["loop"]), profile: "Holed".into(), section: None }));
    let [outline, hole] = TUBE.map(|ring| ring.to_vec());
    beam.profiles = vec![
        LoadedProfile { name: "R".into(), rings: vec![vec![[-100., -50.], [100., -50.], [100., 50.], [-100., 50.]]] },
        LoadedProfile { name: "Tube".into(), rings: vec![outline.clone(), hole.clone()] },
        LoadedProfile { name: "Holed".into(), rings: vec![hole, outline] },
    ];
    beam
}

/// The tube's loops as `Tube` loads them: its outline, then its hole, each counter-clockwise from its south-west corner.
const TUBE: [[[f64; 2]; 4]; 2] =
    [[[-100., -100.], [100., -100.], [100., 100.], [-100., 100.]], [[-50., -50.], [50., -50.], [50., 50.], [-50., 50.]]];

/// Where point `p` is from the nearest triangle of `tris`, mm.
fn off_mesh(p: P3, tris: &[[P3; 3]]) -> f64 {
    tris.iter()
        .map(|[a, b, c]| {
            let n = cross(sub(*b, *a), sub(*c, *a));
            let area = norm(n);
            if area < 1e-12 {
                return f64::INFINITY;
            }
            let n = mul(n, 1. / area);
            let height = dot(sub(p, *a), n).abs();
            let q = sub(p, mul(n, dot(sub(p, *a), n)));
            // Barycentric coordinates of q, each a share of the triangle's area.
            let share = |u: P3, v: P3| dot(cross(sub(v, u), sub(q, u)), n) / area;
            let inside = [share(*a, *b), share(*b, *c), share(*c, *a)].iter().all(|w| *w >= -1e-9);
            if inside { height } else { f64::INFINITY }
        })
        .fold(f64::INFINITY, f64::min)
}

/// Every face of form `form` of component `g` sampled on a five-by-five grid of (u, v): each point it gives lies on the
/// triangles the component is drawn with, its normal of unit length; each face gives some.
fn on_the_drawn_mesh(s: &Session, g: Guid, form: &str) {
    let Some(Element::Component(c)) = s.model.elements.get(g) else { panic!("no component") };
    let tris: Vec<[P3; 3]> = s.model.component_pieces(c).into_iter().flat_map(|p| p.tris).collect();
    let names = faces::faces(&s.model, g, form).unwrap();
    assert!(!names.is_empty());
    for name in names {
        let f = faces::face(&s.model, &FaceRef { instance: g, form: form.into(), face: name.clone() }).unwrap();
        let mut found = 0;
        for i in 0..=4 {
            for j in 0..=4 {
                let (u, v) = (i as f64 / 4., j as f64 / 4.);
                match f.at(u, v) {
                    Ok(p) => {
                        found += 1;
                        assert!(off_mesh(p.point, &tris) < 1e-6, "{form} {name:?} ({u}, {v}): {p:?} is off the mesh");
                        assert!((norm(p.normal) - 1.).abs() < 1e-9 && (norm(p.along) - 1.).abs() < 1e-9, "{p:?}");
                    }
                    Err(FaceError::Outside { .. }) => {}
                    Err(e) => panic!("{form} {name:?} ({u}, {v}): {e}"),
                }
            }
        }
        assert!(found > 0, "{form} {name:?} gave no point");
        for l in &f.loops {
            assert!(l.iter().all(|p| off_mesh(*p, &tris) < 1e-6), "{form} {name:?}'s boundary is off the mesh");
        }
    }
}

#[test]
fn every_kind_of_forms_faces_lie_on_the_mesh_it_is_drawn_with() {
    let mut s = Session::new();
    // A loft, an extrusion, revolves part and all the way round and a cone.
    load(&mut s, "Blend", &blend());
    load(&mut s, "Box", &box_family());
    load(&mut s, "Part", &revolve_family(30., 150., true));
    load(&mut s, "Whole", &revolve_family(0., 360., true));
    load(&mut s, "Cone", &cone_family());
    // An open extrusion: two lines, an L, carried up.
    let mut wall = family(vec![
        point("w0", [0., 0., 0.], None),
        point("w1", [1000., 0., 0.], None),
        point("w2", [1000., 800., 0.], None),
        line("m0", "w0", "w1"),
        line("m1", "w1", "w2"),
    ]);
    wall.nodes.push(node(
        "wall",
        Operation::Extrude { chain: chain(&["m1", "m0"]), distance: Expr::Number(700.), direction: Some([0., 0., 1.]) },
    ));
    load(&mut s, "Wall", &wall);
    // A patch of four lines whose corners don't lie in one plane, and a smooth closed spline extruded.
    let mut patch = family(vec![
        point("v0", [0., 0., 0.], None),
        point("v1", [1000., 0., 0.], None),
        point("v2", [1000., 800., 300.], None),
        point("v3", [0., 800., 0.], None),
    ]);
    patch.nodes.extend((0..4).map(|k| line(&format!("n{k}"), &format!("v{k}"), &format!("v{}", (k + 1) % 4))));
    patch.nodes.push(node("patch", Operation::Patch { chain: chain(&["n0", "n1", "n2", "n3"]) }));
    load(&mut s, "Patch", &patch);
    let mut round = family(
        [[0., 0., 0.], [800., -200., 0.], [1200., 400., 0.], [600., 900., 0.], [-100., 500., 0.]]
            .iter()
            .enumerate()
            .map(|(k, p)| point(&format!("s{k}"), *p, None))
            .collect(),
    );
    round.nodes.push(node("ring", Operation::Spline { points: (0..5).map(|k| format!("s{k}")).collect(), closed: true }));
    round
        .nodes
        .push(node("drum", Operation::Extrude { chain: chain(&["ring"]), distance: Expr::Number(400.), direction: Some([0., 0., 1.]) }));
    load(&mut s, "Drum", &round);
    // A sweep of a section drawn in the family up a rail, and sweeps of loaded profiles along an L and round a closed path.
    load(&mut s, "Column", &column_family());
    load(&mut s, "Beam", &beam_family());
    // Each placed turned 0, 30 or 60 degrees and every other one mirrored: the faces are placed apart from the view's pieces
    // (`component_axes`, against `component_placement`), so only a turned component holds the two to each other.
    let placed: Vec<(Guid, &str)> = [
        ("Blend", "blend"),
        ("Box", "box"),
        ("Part", "turn"),
        ("Whole", "turn"),
        ("Cone", "turn"),
        ("Wall", "wall"),
        ("Patch", "patch"),
        ("Drum", "drum"),
        ("Column", "column"),
        ("Beam", "beam"),
        ("Beam", "tube"),
        ("Beam", "pipe"),
    ]
    .into_iter()
    .enumerate()
    .map(|(k, (name, form))| (place_turned(&mut s, name, [k as f64 * 10000., 3000.], 30. * (k % 3) as f64, k % 2 == 1), form))
    .collect();
    for (g, form) in &placed {
        on_the_drawn_mesh(&s, *g, form);
    }
    let names = |k: usize| faces::faces(&s.model, placed[k].0, placed[k].1).unwrap();
    assert_eq!(names(5), vec![curve("m0"), curve("m1")], "an open extrusion: its sides alone, as the chain runs (m1 as drawn)");
    assert_eq!(names(6), vec![FaceId::All]);
    assert_eq!(names(7), vec![FaceId::Start, FaceId::End, curve("ring")], "a spline makes one side");
    let ring = faces::face(&s.model, &FaceRef { instance: placed[7].0, form: "drum".into(), face: curve("ring") }).unwrap();
    assert_eq!(ring.loops.len(), 2, "all the way round: its loops at the base and the top");
    assert_eq!(names(8), [FaceId::Start, FaceId::End].into_iter().chain((0..4).map(|k| curve(&format!("x{k}")))).collect::<Vec<_>>());
    assert_eq!(names(9), [FaceId::Start, FaceId::End].into_iter().chain((0..4).map(|k| edge("R", k))).collect::<Vec<_>>());
    assert_eq!(names(10), (0..8).map(|k| edge("Tube", k)).collect::<Vec<_>>());
    assert_eq!(names(11), (0..8).map(|k| edge("Holed", k)).collect::<Vec<_>>());
}

#[test]
fn a_section_through_forms_that_overlap_is_their_union_with_its_holes() {
    // The ring a rectangle turned all the way round makes (500 to 1000 mm from its axis, 1000 high), and a box from inside
    // the ring out to the east, 500 high.
    let mut d = revolve_family(0., 360., true);
    let corners = [[800., -200., 0.], [2500., -200., 0.], [2500., 200., 0.], [800., 200., 0.]];
    d.nodes.extend(corners.iter().enumerate().map(|(k, p)| point(&format!("s{k}"), *p, None)));
    d.nodes.extend((0..4).map(|k| line(&format!("m{k}"), &format!("s{k}"), &format!("s{}", (k + 1) % 4))));
    d.nodes.push(node(
        "slab",
        Operation::Extrude { chain: chain(&["m0", "m1", "m2", "m3"]), distance: Expr::Number(500.), direction: Some([0., 0., 1.]) },
    ));
    let mut s = Session::new();
    load(&mut s, "Ring", &d);
    let g = place(&mut s, "Ring", [0., 0.], false);
    let radius = |p: &crate::geom::P2| p.0.hypot(p.1);
    for z in [250., 750.] {
        let cut = faces::section(&s.model, g, z).unwrap();
        assert_eq!(cut.regions.len(), 1, "at {z}: {cut:?}");
        let region = &cut.regions[0];
        assert_eq!(region.holes.len(), 1, "at {z}: {region:?}");
        assert!(region.holes[0].iter().all(|p| (radius(p) - 500.).abs() < 1e-6), "at {z}: {:?}", region.holes[0]);
        assert!(crate::geom::area(&region.holes[0]) < 0., "a hole runs clockwise");
        assert!(crate::geom::area(&region.outer) > 0.);
        // Low down the box reaches out of the ring, joined to it; higher up the ring stands alone.
        let reach = region.outer.iter().map(|p| p.0).fold(f64::MIN, f64::max);
        assert!((reach - if z < 500. { 2500. } else { 1000. }).abs() < 1e-6, "at {z}: {reach}");
    }
}

#[test]
fn hostile_references_coordinates_and_elevations_are_refused_plainly() {
    let (mut s, g) = blend_project();
    let face = |s: &Session, r: FaceRef| faces::face(&s.model, &r);
    for bad in [Guid::new(), Guid::default()] {
        let e = face(&s, side_of(bad, "l1")).unwrap_err();
        assert!(matches!(e, FaceError::NoInstance { .. }) && e.is_missing(), "{e}");
        assert!(matches!(faces::section(&s.model, bad, 0.), Err(FaceError::NoInstance { .. })));
    }
    let level = s.model.elements.iter().find(|(_, e)| matches!(e, Element::Level(_))).map(|(id, _)| *id).unwrap();
    let level = s.model.elements.guid(level).unwrap();
    assert!(matches!(face(&s, side_of(level, "l1")), Err(FaceError::NotAComponent { .. })));
    run(
        &mut s,
        "family",
        json!({"name": "Plain", "types": {"A": {}}, "forms": [{"profile": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]], "to": 1000}]}),
    );
    let plain = place(&mut s, "Plain", [0., 0.], false);
    assert!(matches!(face(&s, side_of(plain, "l1")), Err(FaceError::NotAdaptive { .. })));
    assert!(matches!(faces::section(&s.model, plain, 10.), Err(FaceError::NotAdaptive { .. })));
    let long = "x".repeat(100_000);
    for r in [
        FaceRef { form: "nothing".into(), ..side_of(g, "l1") },
        FaceRef { form: "p0".into(), ..side_of(g, "l1") },
        FaceRef { form: long.clone(), ..side_of(g, "l1") },
        side_of(g, "nothing"),
        side_of(g, &long),
        side_of(g, "o1"),
        FaceRef { face: FaceId::All, ..side_of(g, "l1") },
        FaceRef { face: segment("l1", "p0", "p1"), ..side_of(g, "l1") },
        FaceRef { face: edge("R", 0), ..side_of(g, "l1") },
        FaceRef { face: along(curve("l1"), "p0"), ..side_of(g, "l1") },
    ] {
        let e = face(&s, r.clone()).unwrap_err();
        assert!(e.is_missing(), "{r:?}: {e}");
        assert!(e.to_string().chars().count() < 400, "{e}");
    }
    let f = face(&s, side_of(g, "l1")).unwrap();
    for (u, v) in [(f64::NAN, 0.5), (0.5, f64::INFINITY), (-0.1, 0.5), (0.5, 1.0000001), (f64::NEG_INFINITY, f64::NAN)] {
        assert!(matches!(f.at(u, v), Err(FaceError::Coordinates { .. })), "({u}, {v})");
    }
    for z in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300] {
        assert!(matches!(faces::section(&s.model, g, z), Err(FaceError::Elevation { .. })), "{z}");
    }
}

#[test]
fn a_level_and_a_height_that_meet_an_elevation_only_to_within_rounding_still_cut_the_footprint_and_nothing_over_the_top() {
    // A level at 8 ft and a blend 8 ft 6 in tall on it: in floating point 2438.4 + 2590.8 is 5029.200000000001, a hair over the
    // level at 16 ft 6 in, which still cuts nothing of it.
    let mut s = Session::new();
    load(&mut s, "Blend", &blend());
    run(&mut s, "level", json!({"name": "Eight", "elevation": 2438.4}));
    let id = run(&mut s, "component", json!({"family": "Blend", "at": [0, 0], "level": "Eight", "params": {"Height": 2590.8}}))["id"]
        .as_u64()
        .unwrap();
    let g = s.model.elements.guid(id).unwrap();
    assert!(std::hint::black_box(2438.4_f64) + 2590.8 > 5029.2, "the sum rounds up");
    let top = faces::section(&s.model, g, 5029.2).unwrap();
    assert!(top.regions.is_empty(), "nothing stands over its top: {top:?}");
    let base = faces::section(&s.model, g, 2438.4).unwrap();
    assert_eq!(base.regions.len(), 1, "{base:?}");
    assert_eq!(base.regions[0].outer.len(), 4, "the square: {base:?}");
    // Stood 0.2 up from a level at 0.1, its base is at 0.30000000000000004: an elevation of 0.3 still cuts its footprint.
    run(&mut s, "level", json!({"name": "Tenth", "elevation": 0.1}));
    let id =
        run(&mut s, "component", json!({"family": "Blend", "at": [20000, 0], "level": "Tenth", "offset": 0.2}))["id"].as_u64().unwrap();
    let g = s.model.elements.guid(id).unwrap();
    assert!(std::hint::black_box(0.1_f64) + 0.2 > 0.3, "the sum rounds up");
    let base = faces::section(&s.model, g, 0.3).unwrap();
    assert_eq!(base.regions.len(), 1, "{base:?}");
    assert_eq!(base.regions[0].outer.len(), 4, "the square: {base:?}");
}

#[test]
fn a_key_a_later_version_adds_inside_a_face_name_is_left_out_when_a_file_is_read() {
    let instance = Guid::new().to_string();
    let later = json!([
        {"instance": instance, "form": "f", "face": "start"},
        {"instance": instance, "form": "f", "face": {"side": "l1", "occurrence": 1}},
        {"instance": instance, "form": "f", "face": {"edge": 2, "profile": "P", "weight": 3}},
    ]);
    // Read strictly, as a command's params are, a key it doesn't know is refused.
    assert!(serde_json::from_value::<Vec<FaceRef>>(later.clone()).is_err());
    // Read kindly, as a file is, each is found where it is and left out, and the rest reads.
    let found = crate::lenient::unknown::<Vec<FaceRef>>(&later);
    assert_eq!(found, ["/1/face/occurrence", "/2/face/weight"]);
    let mut kind = later;
    for p in &found {
        crate::lenient::remove(&mut kind, p);
    }
    let read: Vec<FaceRef> = serde_json::from_value(kind).unwrap();
    assert_eq!([read[1].face.clone(), read[2].face.clone()], [curve("l1"), edge("P", 2)]);
}

/// [`box_family`] with its depth `Height` less 2500: 500 at Height's 3000, none at 2500, which no extrusion can be.
fn deep_box() -> Definition {
    let mut d = box_family();
    for n in &mut d.nodes {
        if let Operation::Extrude { distance, .. } = &mut n.operation {
            *distance = Expr::Formula("Height - 2500".into());
        }
    }
    d
}

#[test]
fn a_form_that_doesnt_build_where_the_component_stands_is_unbuilt_and_comes_back_with_its_values() {
    let mut s = Session::new();
    load(&mut s, "Box", &deep_box());
    let g = place(&mut s, "Box", [0., 0.], false);
    let r = FaceRef { instance: g, form: "box".into(), face: curve("k1") };
    assert!(faces::face(&s.model, &r).is_ok());
    let id = s.model.elements.id(g).unwrap();
    run(&mut s, "modify", json!({"id": id, "params": {"Height": 2500}}));
    let e = faces::face(&s.model, &r).unwrap_err();
    assert!(matches!(e, FaceError::Unbuilt { .. }) && !e.is_missing() && !e.is_ambiguous(), "{e}");
    assert!(e.to_string().contains("`box`") && e.to_string().contains("distance"), "which form, and why: {e}");
    assert!(matches!(faces::faces(&s.model, g, "box"), Err(FaceError::Unbuilt { .. })));
    // A section without the box would be no section of it: it says so instead.
    let e = faces::section(&s.model, g, 100.).unwrap_err();
    assert!(matches!(e, FaceError::Unbuilt { .. }) && e.to_string().contains("`box`"), "{e}");
    run(&mut s, "modify", json!({"id": id, "params": {"Height": 3000}}));
    let f = faces::face(&s.model, &r).unwrap();
    assert!(close(at(&f, 0., 1.).point, [1000., 0., 500.]), "back where it was");
}

#[test]
fn a_void_and_a_hidden_form_have_no_faces_to_stand_on() {
    let mut d = box_family();
    // A void through the box (from under it to over it), and a second box in the first that shows only while Height isn't 3000.
    let corners = [[200., 200., -100.], [400., 200., -100.], [400., 400., -100.], [200., 400., -100.]];
    d.nodes.extend(corners.iter().enumerate().map(|(k, p)| point(&format!("h{k}"), *p, None)));
    d.nodes.extend((0..4).map(|k| line(&format!("j{k}"), &format!("h{k}"), &format!("h{}", (k + 1) % 4))));
    let mut cutter = node(
        "cutter",
        Operation::Extrude { chain: chain(&["j0", "j1", "j2", "j3"]), distance: Expr::Number(700.), direction: Some([0., 0., 1.]) },
    );
    cutter.appearance.void = true;
    let mut shed = node(
        "shed",
        Operation::Extrude { chain: chain(&["k0", "k1", "k2", "k3"]), distance: Expr::Number(300.), direction: Some([0., 0., 1.]) },
    );
    shed.appearance.visible = Some(Expr::Formula("Height - 3000".into()));
    d.nodes.extend([cutter, shed]);
    let mut s = Session::new();
    load(&mut s, "Box", &d);
    let g = place(&mut s, "Box", [0., 0.], false);
    let named = |form: &str, face: FaceId| FaceRef { instance: g, form: form.into(), face };
    // A void cuts the solids and has no faces of its own: none to find, whatever the component's values.
    for face in [FaceId::End, curve("k1")] {
        let e = faces::face(&s.model, &named("cutter", face)).unwrap_err();
        assert!(e.is_missing() && e.to_string().contains("void"), "{e}");
    }
    assert!(faces::faces(&s.model, g, "cutter").is_err_and(|e| e.is_missing()));
    // A form hidden where the component stands has none there now: they come back when it shows.
    for face in [FaceId::End, curve("k1")] {
        let e = faces::face(&s.model, &named("shed", face)).unwrap_err();
        assert!(matches!(e, FaceError::Unbuilt { .. }) && e.to_string().contains("hidden"), "{e}");
    }
    assert!(matches!(faces::faces(&s.model, g, "shed"), Err(FaceError::Unbuilt { .. })));
    assert!(faces::face(&s.model, &named("box", FaceId::End)).is_ok());
    // The section is the box's, the void's hole through it.
    let cut = faces::section(&s.model, g, 250.).unwrap();
    assert_eq!(cut.regions.len(), 1, "{cut:?}");
    assert_eq!(cut.regions[0].holes.len(), 1, "{cut:?}");
    let id = s.model.elements.id(g).unwrap();
    run(&mut s, "modify", json!({"id": id, "params": {"Height": 3100}}));
    assert!(faces::face(&s.model, &named("shed", curve("k1"))).is_ok());
}

#[test]
fn a_cap_is_cut_as_it_always_was_where_that_leaves_no_flat_triangle() {
    // A triangle with a point a third of the way along its slanted side, 75 m long, a micrometre out of it: plain ear clipping
    // cuts that point off first, as a sliver whose doubled area (0.08 mm²) a mesh keeps; ears only at corners that turn cut it
    // otherwise. A form built before is built the same, so what is hosted on its faces, edges and vertices still finds them.
    let (a, b, d) = ([0., 0., 0.], [60000., 46000., 0.], [0., 46000., 0.]);
    let side = sub(b, a);
    let out = mul([side[1], -side[0], 0.], 1e-6 / norm(side));
    let p = add(add(a, mul(side, 1. / 3.)), out);
    let points = [p, b, d, a];
    // Flat in the plan, a cap is cut in it, from its first point.
    let flat = |points: &[P3]| -> Vec<crate::geom::P2> {
        points.iter().map(|q| crate::geom::P2(q[0] - points[0][0], q[1] - points[0][1])).collect()
    };
    let sliver = |points: &[P3], t: &[usize; 3]| norm(cross(sub(points[t[1]], points[t[0]]), sub(points[t[2]], points[t[0]]))) < EPS;
    let plain = crate::geom::triangulate(&flat(&points));
    assert_ne!(plain, crate::geom::triangulate_turning(&flat(&points), 1e-9), "the two cut it differently");
    assert!(!plain.iter().any(|t| sliver(&points, t)));
    assert_eq!(super::geometry::cap(&points).unwrap(), plain, "as it always was");
    // A square with a point a hair out of its east side and one out of its north side, as a loft's end sampled along its
    // sides has them: plain ear clipping cuts a flat triangle there, which a mesh refuses, so the corners that turn are cut.
    let points = [[4. + 1e-12, 2., 0.], [4., 4., 0.], [2., 4. + 1e-12, 0.], [0., 4., 0.], [0., 0., 0.], [4., 0., 0.]];
    assert!(crate::geom::triangulate(&flat(&points)).iter().any(|t| sliver(&points, t)));
    let tris = super::geometry::cap(&points).unwrap();
    assert_eq!(tris, crate::geom::triangulate_turning(&flat(&points), 1e-9));
    assert!(tris.len() == 4 && !tris.iter().any(|t| sliver(&points, t)), "{tris:?}");
}

#[test]
fn a_sides_u_runs_along_its_curve_as_drawn_whichever_way_the_chain_runs() {
    // The box with k1 drawn from b2 back to b1, against the way round its chain runs from k0; then walked from k1 as drawn.
    let with = |order: [&str; 4]| {
        let mut d = box_family();
        for n in &mut d.nodes {
            let id = n.id.clone();
            match &mut n.operation {
                Operation::Line { a, b } if id == "k1" => (*a, *b) = ("b2".into(), "b1".into()),
                Operation::Extrude { chain: c, .. } => *c = chain(&order),
                _ => {}
            }
        }
        d
    };
    let mut s = Session::new();
    for (name, order) in [("Box A", ["k0", "k1", "k2", "k3"]), ("Box B", ["k1", "k2", "k3", "k0"])] {
        load(&mut s, name, &with(order));
        let g = place(&mut s, name, [0., 0.], false);
        let f = faces::face(&s.model, &FaceRef { instance: g, form: "box".into(), face: curve("k1") }).unwrap();
        let p = at(&f, 0., 0.5);
        assert!(close(p.point, [1000., 800., 250.]), "{name}: u starts where k1 is drawn from, b2: {p:?}");
        assert!(close(p.along, [0., -1., 0.]), "{name}: and runs as it is drawn, to b1: {p:?}");
        assert!(close(p.normal, [1., 0., 0.]), "{name}: {p:?}");
        assert!(close(at(&f, 1., 0.5).point, [1000., 0., 250.]), "{name}");
    }
}

#[test]
fn a_sweeps_named_sides_are_the_faces_along_those_edges() {
    let mut s = Session::new();
    load(&mut s, "Column", &column_family());
    load(&mut s, "Beam", &beam_family());
    let column = place(&mut s, "Column", [0., 0.], false);
    let beam = place(&mut s, "Beam", [0., 0.], false);
    let face = |g: Guid, form: &str, face: FaceId| {
        faces::face(&s.model, &FaceRef { instance: g, form: form.into(), face: face.clone() })
            .unwrap_or_else(|e| panic!("{form} {face:?}: {e}"))
    };
    // The column's sides halfway up: each at the middle of its line, looking out of the section, u along the line as drawn.
    let sides = [
        ("x0", [0., -100., 1500.], [0., -1., 0.], [1., 0., 0.]),
        ("x1", [200., 0., 1500.], [1., 0., 0.], [0., 1., 0.]),
        ("x2", [0., 100., 1500.], [0., 1., 0.], [-1., 0., 0.]),
        ("x3", [-200., 0., 1500.], [-1., 0., 0.], [0., -1., 0.]),
    ];
    for (id, point, normal, along) in sides {
        let p = at(&face(column, "column", curve(id)), 0.5, 0.5);
        assert!(close(p.point, point) && close(p.normal, normal) && close(p.along, along), "{id}: {p:?}");
    }
    // The tube halfway along its first leg, from g0 east to g1, where the profile's x runs north and its y up: each edge of its
    // outline and of its hole is the face in that edge's plane, looking out of the solid (into the hole, for the hole's).
    let edges = [
        (0, 0, 2, -100., [0., 0., -1.]),
        (0, 1, 1, 100., [0., 1., 0.]),
        (0, 2, 2, 100., [0., 0., 1.]),
        (0, 3, 1, -100., [0., -1., 0.]),
        (1, 0, 2, -50., [0., 0., 1.]),
        (1, 1, 1, 50., [0., -1., 0.]),
        (1, 2, 2, 50., [0., 0., -1.]),
        (1, 3, 1, -50., [0., 1., 0.]),
    ];
    for (ring, e, axis, value, normal) in edges {
        let f = face(beam, "tube", edge("Tube", 4 * ring + e));
        let p = at(&f, 0.5, 0.125);
        assert!((p.point[axis] - value).abs() < 1e-6 && close(p.normal, normal), "loop {ring} edge {e}: {p:?}");
        assert!(p.point[0] > 0. && p.point[0] < 2000., "loop {ring} edge {e}: on the first leg, {p:?}");
        // u runs along the edge the way its loop is loaded, from its point to the next: a hole's too, which the sweep turns
        // round. Halfway between the leg's mitred ends each point of the profile is halfway along the leg, at x 1000.
        let (from, to) = (TUBE[ring][e], TUBE[ring][(e + 1) % 4]);
        let (start, end) = (at(&f, 0., 0.125).point, at(&f, 1., 0.125).point);
        assert!(close(start, [1000., from[0], from[1]]) && close(end, [1000., to[0], to[1]]), "loop {ring} edge {e}: {start:?} {end:?}");
        assert!(dot(p.along, [0., to[0] - from[0], to[1] - from[1]]) > 0.5, "loop {ring} edge {e}: {p:?}");
    }
    // Loaded hole first, a profile's edges are numbered through its loops in that order: edge 0 is the hole's first, 4 the
    // outline's.
    for (e, z, normal) in [(0, -50., [0., 0., 1.]), (4, -100., [0., 0., -1.])] {
        let p = at(&face(beam, "pipe", edge("Holed", e)), 0.5, 0.125);
        assert!(p.point[1].abs() < 1e-6 && (p.point[2] - z).abs() < 1e-6 && close(p.normal, normal), "edge {e}: {p:?}");
    }
    // An edge named without its profile is the sweep's profile's; named with another profile, it is none of this sweep's.
    let p = at(&face(beam, "tube", FaceId::Edge(Edge { edge: 4, profile: None, along: None })), 0.5, 0.125);
    assert!((p.point[2] + 50.).abs() < 1e-6, "{p:?}");
    let e = faces::face(&s.model, &FaceRef { instance: beam, form: "tube".into(), face: edge("R", 4) }).unwrap_err();
    assert!(e.is_missing() && e.to_string().contains("`Tube`, not `R`"), "{e}");
}

/// A column as [`column_family`]'s, swept up two lines, one over the other (`r1` from the foot to halfway, `r2` on up), and the
/// rectangle `R` loaded as a profile and swept up them too (`bar`).
fn stacked_family() -> Definition {
    let mut d = family(vec![
        point("c0", [0., 0., 0.], None),
        point("c2", [0., 0., 1500.], None),
        point("c1", [0., 0., 3000.], None),
        line("r1", "c0", "c2"),
        line("r2", "c2", "c1"),
    ]);
    let corners = [[-200., -100., 0.], [200., -100., 0.], [200., 100., 0.], [-200., 100., 0.]];
    d.nodes.extend(corners.iter().enumerate().map(|(k, p)| point(&format!("d{k}"), *p, None)));
    d.nodes.extend((0..4).map(|k| line(&format!("x{k}"), &format!("d{k}"), &format!("d{}", (k + 1) % 4))));
    d.nodes.push(node(
        "column",
        Operation::Sweep { path: chain(&["r1", "r2"]), profile: String::new(), section: Some(chain(&["x0", "x1", "x2", "x3"])) },
    ));
    d.nodes.push(node("bar", Operation::Sweep { path: chain(&["r1", "r2"]), profile: "R".into(), section: None }));
    d.profiles = vec![LoadedProfile { name: "R".into(), rings: vec![vec![[-100., -50.], [100., -50.], [100., 50.], [-100., 50.]]] }];
    d
}

#[test]
fn a_sweep_along_a_path_of_several_curves_has_a_side_along_each() {
    let mut s = Session::new();
    load(&mut s, "Stacked", &stacked_family());
    let g = place(&mut s, "Stacked", [0., 0.], false);
    let named = |form: &str, face: FaceId| faces::face(&s.model, &FaceRef { instance: g, form: form.into(), face });
    // Each piece of the section makes a side along each line of the path: in turn as the section runs, then up the path.
    let sides = (0..4).flat_map(|k| ["r1", "r2"].map(|r| along(curve(&format!("x{k}")), r)));
    let expected: Vec<FaceId> = [FaceId::Start, FaceId::End].into_iter().chain(sides).collect();
    assert_eq!(faces::faces(&s.model, g, "column").unwrap(), expected);
    // Each along its own line: x1, the east side, from the foot to halfway along r1, and on up along r2.
    for (r, low, high) in [("r1", 0., 1500.), ("r2", 1500., 3000.)] {
        let f = named("column", along(curve("x1"), r)).unwrap();
        assert!(close(at(&f, 0.5, 0.).point, [200., 0., low]) && close(at(&f, 0.5, 1.).point, [200., 0., high]), "{r}");
        let p = at(&f, 0.5, 0.5);
        assert!(close(p.point, [200., 0., (low + high) / 2.]) && close(p.normal, [1., 0., 0.]), "{r}: {p:?}");
        assert_eq!(f.loops.len(), 1, "{r}");
    }
    // Named without the line it runs along, a side is either one: ambiguous, its full names listed.
    match named("column", curve("x1")) {
        Err(FaceError::Ambiguous { candidates, .. }) => assert_eq!(candidates, [along(curve("x1"), "r1"), along(curve("x1"), "r2")]),
        other => panic!("{other:?}"),
    }
    let e = named("column", along(curve("x1"), "rail")).unwrap_err();
    assert!(e.is_missing() && e.to_string().contains("`r1`, `r2`"), "{e}");
    // A loaded profile's edges the same.
    let f = named("bar", along(edge("R", 1), "r2")).unwrap();
    assert!((at(&f, 0.5, 0.5).point[2] - 2250.).abs() < 1e-6);
    assert!(named("bar", edge("R", 1)).is_err_and(|e| e.is_ambiguous()));
}

#[test]
fn a_side_along_a_path_of_one_curve_is_named_without_it_and_found_with_it_too() {
    let mut s = Session::new();
    load(&mut s, "Column", &column_family());
    load(&mut s, "Box", &box_family());
    let column = place(&mut s, "Column", [0., 0.], false);
    let boxed = place(&mut s, "Box", [5000., 0.], false);
    let named = |g: Guid, form: &str, face: FaceId| faces::face(&s.model, &FaceRef { instance: g, form: form.into(), face });
    let expected: Vec<FaceId> = [FaceId::Start, FaceId::End].into_iter().chain((0..4).map(|k| curve(&format!("x{k}")))).collect();
    assert_eq!(faces::faces(&s.model, column, "column").unwrap(), expected, "named without the one curve of its path");
    let plain = named(column, "column", curve("x1")).unwrap();
    let with = named(column, "column", along(curve("x1"), "rail")).unwrap();
    assert_eq!(plain.loops, with.loops);
    // `along` names a curve of a sweep's path: an extrusion has none.
    let e = named(boxed, "box", along(curve("k1"), "k0")).unwrap_err();
    assert!(e.is_missing() && e.to_string().contains("sweep's path"), "{e}");
}

#[test]
fn a_cut_a_hair_over_a_tall_forms_base_or_under_its_top_still_closes_round_its_corners() {
    // The box 3000 tall: two millionths of a millimetre over its base, the cut crosses each side's triangle up its diagonal
    // two thirds of a millionth from the corner, a piece shorter than two points of a section are told apart by while its two
    // ends are still two of them. Left out, the outline breaks at every corner and closes nowhere. The same under its top.
    let mut d = box_family();
    for n in &mut d.nodes {
        if let Operation::Extrude { distance, .. } = &mut n.operation {
            *distance = Expr::Number(3000.);
        }
    }
    let mut s = Session::new();
    load(&mut s, "Tall", &d);
    let g = place(&mut s, "Tall", [0., 0.], false);
    let corners = [[0., 0.], [1000., 0.], [1000., 800.], [0., 800.]].map(|[x, y]| crate::geom::P2(x, y));
    for z in [2e-6, 3000. - 2e-6] {
        let cut = faces::section(&s.model, g, z).unwrap();
        assert_eq!(cut.regions.len(), 1, "at {z}: {cut:?}");
        let outer = &cut.regions[0].outer;
        assert_eq!(outer.len(), 4, "at {z}: {outer:?}");
        assert!(corners.iter().all(|c| outer.iter().any(|p| p.dist(*c) < 1e-6)), "at {z}: {outer:?}");
    }
}

#[test]
fn a_section_is_refused_while_the_family_draws_forms_of_its_own_beside_its_adaptive_ones() {
    // The box, with a plinth of the family's own forms under it, or a stake of a nested family beside it: the project draws
    // them with the box, and a section of the box alone would leave them out without a word.
    let mut s = Session::new();
    let square = |size: f64| json!([[0, 0], [size, 0], [size, size], [0, size]]);
    run(
        &mut s,
        "family",
        json!({"name": "Plinth", "types": {"A": {}}, "adaptive": box_family(), "forms": [{"profile": square(2000.), "to": 100}]}),
    );
    run(
        &mut s,
        "family",
        json!({"name": "Staked", "types": {"A": {}}, "adaptive": box_family(),
               "nested": [{"name": "Stake", "family": {"category": "generic", "types": {"S": {}},
                                                       "forms": [{"profile": square(100.), "to": 1000}]}}],
               "nested_instances": [{"family": "Stake", "type": "S", "at": [2000, 0]}]}),
    );
    for name in ["Plinth", "Staked"] {
        let g = place(&mut s, name, [0., 0.], false);
        let Some(Element::Component(c)) = s.model.elements.get(g) else { panic!("no component") };
        assert!(s.model.component_pieces(c).len() > 1, "{name}: drawn beside the box");
        let e = faces::section(&s.model, g, 50.).unwrap_err();
        assert!(matches!(e, FaceError::Unbuilt { .. }) && !e.is_missing(), "{name}: {e}");
        let said = e.to_string();
        assert!(said.contains(name) && said.contains("beside its adaptive forms"), "{name}: {e}");
        // It builds, and is drawn: the message doesn't say otherwise, and says what to do.
        assert!(!said.contains("doesn't build") && said.contains("take them out of the family"), "{name}: {e}");
        // The box's own faces are what they were.
        let f = faces::face(&s.model, &FaceRef { instance: g, form: "box".into(), face: curve("k1") }).unwrap();
        assert!(close(at(&f, 0.5, 0.5).point, [1000., 400., 250.]), "{name}");
    }
}

/// How many pieces the project draws component `g` with.
fn drawn(s: &Session, g: Guid) -> usize {
    let Some(Element::Component(c)) = s.model.elements.get(g) else { panic!("no component") };
    s.model.component_pieces(c).len()
}

#[test]
fn a_section_is_had_while_what_the_family_has_of_its_own_beside_its_adaptive_forms_draws_no_solid() {
    // The box, with a plinth of the family's own that shows while `Plinth` is on, or with nested families that draw no solid:
    // one of symbols alone, one of a void alone, and a stake hidden. The project draws the box alone, and the section is the
    // box's, its footprint 1000 by 800.
    let mut s = Session::new();
    let square = |size: f64| json!([[0, 0], [size, 0], [size, size], [0, size]]);
    run(
        &mut s,
        "family",
        json!({"name": "Podium", "types": {"A": {}}, "adaptive": box_family(),
               "parameters": [{"name": "Plinth", "kind": "yesno", "instance": true, "value": false},
                              {"name": "Depth", "kind": "length", "instance": true, "value": 100}],
               "forms": [{"profile": square(2000.), "to": "Depth", "visible": "Plinth"}]}),
    );
    let generic = |more: Value| {
        let mut f = json!({"category": "generic", "types": {"S": {}}});
        f.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        f
    };
    run(
        &mut s,
        "family",
        json!({"name": "Marked", "types": {"A": {}}, "adaptive": box_family(),
               "nested": [{"name": "Mark", "family": generic(json!({"symbols": [{"line": [[0, 0], [100, 0]]}]}))},
                          {"name": "Hollow", "family": generic(json!({"forms": [{"void": true, "profile": square(100.), "to": 1000}]}))},
                          {"name": "Stake", "family": generic(json!({"forms": [{"profile": square(100.), "to": 1000}]}))}],
               "nested_instances": [{"family": "Mark", "type": "S", "at": [2000, 0]},
                                    {"family": "Hollow", "type": "S", "at": [2000, 0]},
                                    {"family": "Stake", "type": "S", "at": [2000, 0], "visible": 0}]}),
    );
    let footprint = |s: &Session, g: Guid| -> Result<f64, FaceError> {
        Ok(faces::section(&s.model, g, 50.)?.regions.iter().map(|r| crate::geom::area(&r.outer)).sum())
    };
    for name in ["Podium", "Marked"] {
        let g = place(&mut s, name, [0., 0.], false);
        assert_eq!(drawn(&s, g), 1, "{name}: the box alone is drawn");
        let area = footprint(&s, g).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!((area - 800_000.).abs() < 1e-6, "{name}: {area}");
    }
    // The plinth shown, the project draws it beside the box, and the section is refused; hidden again, the section is had.
    let g = place(&mut s, "Podium", [10000., 0.], false);
    let id = s.model.elements.id(g).unwrap();
    run(&mut s, "modify", json!({"id": id, "params": {"Plinth": true}}));
    assert_eq!(drawn(&s, g), 2);
    let e = footprint(&s, g).unwrap_err();
    assert!(matches!(e, FaceError::Unbuilt { .. }) && e.to_string().contains("beside its adaptive forms"), "{e}");
    run(&mut s, "modify", json!({"id": id, "params": {"Plinth": false}}));
    assert!(footprint(&s, g).is_ok_and(|area| (area - 800_000.).abs() < 1e-6));
    // Shown with no depth, the plinth doesn't build, and the project draws none of the component (a model the checks refuse,
    // set here by hand): the section is refused still, saying so.
    if let Some(Element::Component(c)) = s.model_mut().elements.get_mut(id) {
        c.params.extend([("Plinth".to_string(), json!(true)), ("Depth".to_string(), json!(0))]);
    }
    assert_eq!(drawn(&s, g), 0);
    let e = footprint(&s, g).unwrap_err();
    assert!(matches!(e, FaceError::Unbuilt { .. }) && e.to_string().contains("the project draws none of it"), "{e}");
}

#[test]
fn a_component_cut_by_cut_geometry_is_cut_in_its_section_as_the_project_draws_it() {
    // The box, and the box turned and mirrored, each with a void family's square void 200 by 200 standing through its middle,
    // which Cut Geometry cuts it by: the project draws each with a hole there, and the section has it too.
    let mut s = Session::new();
    load(&mut s, "Box", &box_family());
    run(
        &mut s,
        "family",
        json!({"name": "Notch", "category": "generic", "types": {"A": {}}, "options": {"cut_with_voids_when_loaded": true},
               "forms": [{"void": true, "profile": [[-100, -100], [100, -100], [100, 100], [-100, 100]], "from": -100, "to": 700}]}),
    );
    for (at, angle, mirrored) in [([0., 0.], 0., false), ([5000., 0.], 30., true)] {
        let g = place_turned(&mut s, "Box", at, angle, mirrored);
        // The box's middle, (500, 400) in its own axes: mirrored across its x, then turned, then moved to its point.
        let (x, y) = (500., if mirrored { -400. } else { 400. });
        let (sin, cos) = f64::to_radians(angle).sin_cos();
        let middle = [at[0] + x * cos - y * sin, at[1] + x * sin + y * cos];
        let notch = run(&mut s, "component", json!({"family": "Notch", "at": middle}))["id"].clone();
        let id = s.model.elements.id(g).unwrap();
        run(&mut s, "cut_geometry", json!({"target": id, "cutter": notch}));
        let Some(Element::Component(c)) = s.model.elements.get(g) else { panic!("no component") };
        let tris: Vec<[P3; 3]> = s.model.component_pieces(c).into_iter().flat_map(|p| p.tris).collect();
        let cut = faces::section(&s.model, g, 250.).unwrap();
        assert_eq!(cut.regions.len(), 1, "{cut:?}");
        let region = &cut.regions[0];
        assert_eq!(region.holes.len(), 1, "the void's hole, as the project draws it: {region:?}");
        let (outer, hole) = (crate::geom::area(&region.outer), crate::geom::area(&region.holes[0]));
        assert!((outer - 800_000.).abs() < 1e-3 && (hole + 40_000.).abs() < 1e-3, "{outer}, {hole}");
        // On the triangles the project draws it with, the hole's walls among them.
        assert!(region.outer.iter().chain(&region.holes[0]).all(|p| off_mesh([p.0, p.1, 250.], &tris) < 1e-6), "{region:?}");
        // Uncut, it is whole again.
        run(&mut s, "uncut_geometry", json!({"target": id, "cutter": notch}));
        let cut = faces::section(&s.model, g, 250.).unwrap();
        assert!(cut.regions.len() == 1 && cut.regions[0].holes.is_empty(), "{cut:?}");
    }
}

#[test]
fn a_turned_and_mirrored_components_section_and_faces_are_where_it_is_drawn() {
    let mut s = Session::new();
    load(&mut s, "Box", &box_family());
    let g = place_turned(&mut s, "Box", [100., 200.], 30., true);
    // Mirrored across its own x, then turned 30 degrees counter-clockwise, then moved to its point.
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let turned = |v: P3| [v[0] * cos + v[1] * sin, v[0] * sin - v[1] * cos, v[2]];
    let placed = |p: P3| add(turned(p), [100., 200., 0.]);
    let cut = faces::section(&s.model, g, 250.).unwrap();
    assert_eq!(cut.regions.len(), 1, "{cut:?}");
    let outer = &cut.regions[0].outer;
    assert_eq!(outer.len(), 4, "{outer:?}");
    for corner in [[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.], [0., 800., 0.]] {
        let q = placed(corner);
        assert!(outer.iter().any(|p| p.dist(crate::geom::P2(q[0], q[1])) < 1e-6), "{q:?} in {outer:?}");
    }
    assert!(crate::geom::area(outer) > 0., "counter-clockwise, mirrored or not");
    // On the triangles the component is drawn with, which the view places its own way.
    let Some(Element::Component(c)) = s.model.elements.get(g) else { panic!("no component") };
    let tris: Vec<[P3; 3]> = s.model.component_pieces(c).into_iter().flat_map(|p| p.tris).collect();
    assert!(outer.iter().all(|p| off_mesh([p.0, p.1, 250.], &tris) < 1e-6), "{outer:?}");
    // The top's middle, and two sides looking out of the solid where the mirror and the turn put them.
    let face = |face: FaceId| faces::face(&s.model, &FaceRef { instance: g, form: "box".into(), face }).unwrap();
    let top = at(&face(FaceId::End), 0.5, 0.5);
    assert!(close(top.point, placed([500., 400., 500.])) && close(top.normal, [0., 0., 1.]), "{top:?}");
    for (side, point, normal) in [("k0", [500., 0., 250.], [0., -1., 0.]), ("k1", [1000., 400., 250.], [1., 0., 0.])] {
        let p = at(&face(curve(side)), 0.5, 0.5);
        assert!(close(p.point, placed(point)) && close(p.normal, turned(normal)), "{side}: {p:?}");
    }
}

#[test]
fn a_polyline_segment_along_a_revolves_axis_is_told_apart_from_a_segment_it_hasnt() {
    // A cone of one closed polyline: out along the base, up the slant, and back down the axis, which makes no face.
    let d = family(vec![
        point("a0", [0., 0., 0.], None),
        point("a1", [0., 0., 1000.], None),
        point("c", [500., 0., 0.], None),
        line("axis", "a0", "a1"),
        node("poly", Operation::Polyline { points: vec!["a0".into(), "c".into(), "a1".into()], closed: true }),
        node(
            "turn",
            Operation::Revolve { profile: chain(&["poly"]), axis: "axis".into(), start: Expr::Number(0.), end: Expr::Number(360.) },
        ),
    ]);
    let mut s = Session::new();
    load(&mut s, "Cone", &d);
    let g = place(&mut s, "Cone", [0., 0.], false);
    assert_eq!(faces::faces(&s.model, g, "turn").unwrap(), vec![segment("poly", "a0", "c"), segment("poly", "c", "a1")]);
    let missing = |face: FaceId| faces::face(&s.model, &FaceRef { instance: g, form: "turn".into(), face }).unwrap_err();
    // Said of the segment named, either way round, not of the polyline, whose other segments make faces.
    for (a, b) in [("a1", "a0"), ("a0", "a1")] {
        let e = missing(segment("poly", a, b));
        let said = format!("`poly` between `{a}` and `{b}` lies along the revolve's axis");
        assert!(e.is_missing() && e.to_string().contains(&said), "{e}");
    }
    let e = missing(segment("poly", "c", "zz"));
    assert!(e.is_missing() && e.to_string().contains("no segment between `c` and `zz`"), "{e}");
}

#[test]
fn a_file_reads_a_face_names_keys_as_a_command_does() {
    // The keys a command reads a face's name by, as serde names them when it meets one it doesn't know, are those a file read
    // kindly sees into it by.
    let e = serde_json::from_value::<FaceId>(json!({"made_later": 1})).unwrap_err().to_string();
    let mut fields: Vec<&str> = e.split('`').skip(3).step_by(2).collect();
    assert!(fields.contains(&"side") && fields.contains(&"edge"), "{e}");
    let mut keyed: Vec<&str> = faces::KEYS.strip_prefix(crate::lenient::KEYED).unwrap_or_default().split(',').collect();
    fields.sort_unstable();
    keyed.sort_unstable();
    assert_eq!(keyed, fields);
    // So a name with every key a side or an edge has is read whole, nothing left out.
    let instance = Guid::new().to_string();
    for name in [json!({"side": "l", "between": ["a", "b"], "along": "r"}), json!({"edge": 2, "profile": "P", "along": "r"})] {
        let r = json!({"instance": instance, "form": "f", "face": name});
        assert_eq!(crate::lenient::unknown::<FaceRef>(&r), Vec::<String>::new(), "{r}");
        assert!(serde_json::from_value::<FaceRef>(r).is_ok());
    }
}
