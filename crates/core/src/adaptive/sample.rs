//! A reusable four-point panel, as one is made in Revit: four reference points on the family's axes (one of them raised, so the
//! panel is warped), made adaptive and oriented to the instance, a closed profile through them extruded, and a point hosted
//! halfway along a reference line. Then the panels of more points and the framed ones the divided surfaces are tested with.
use super::*;
pub fn four_point_panel() -> Definition {
    let mut nodes = Vec::new();
    for (index, origin) in [(1, [0., 0., 0.]), (2, [1200., 0., 120.]), (3, [1200., 900., 240.]), (4, [0., 900., 0.])] {
        nodes.push(Node {
            id: format!("p{index}"),
            name: format!("Placement {index}"),
            operation: Operation::Point {
                host: Host::Adaptive { number: index, frame: Frame::at(origin), orients: OrientsTo::Instance },
                transform: Transform::default(),
            },
            appearance: Appearance::default(),
        });
    }
    let mut push = |id: &str, operation| nodes.push(Node { id: id.into(), name: id.into(), operation, appearance: Appearance::default() });
    push("outline", Operation::Polyline { points: (1..=4).map(|i| format!("p{i}")).collect(), closed: true });
    push("panel", Operation::Extrude { chain: "outline".into(), distance: Expr::Number(60.), direction: None });
    push("reference", Operation::Line { a: "p1".into(), b: "p2".into() });
    push(
        "midpoint",
        Operation::Point {
            host: Host::Curve {
                curve: "reference".into(),
                location: CurveLocation { measurement: Measurement::NormalizedSegmentLength, value: Expr::Number(0.5), from_end: false },
                orientation: Orientation::ProjectInterpolatedNormals,
            },
            transform: Transform::default(),
        },
    );
    Definition { nodes, ..Definition::default() }
}

/// A placement point numbered `number` where the family has it at `origin`, oriented as `orients` says.
fn placement(number: u32, origin: P3, orients: OrientsTo) -> Node {
    Node {
        id: format!("p{number}"),
        name: format!("Placement {number}"),
        operation: Operation::Point { host: Host::Adaptive { number, frame: Frame::at(origin), orients }, transform: Transform::default() },
        appearance: Appearance::default(),
    }
}

/// A node named as its id.
fn node(id: &str, operation: Operation) -> Node {
    Node { id: id.into(), name: id.into(), operation, appearance: Appearance::default() }
}

fn names(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| s.to_string()).collect()
}

/// A loft's profiles, one curve each.
fn chains(ids: &[&str]) -> Vec<Chain> {
    ids.iter().map(|s| Chain::from(*s)).collect()
}

/// A point on point `on`, `offset` mm along its X, Y and Z.
fn offset(id: &str, on: &str, offset: P3) -> Node {
    node(
        id,
        Operation::Point {
            host: Host::Frame { point: on.into() },
            transform: Transform { offset: offset.map(Expr::Number), rotation: Default::default() },
        },
    )
}

/// A six-point panel, two cells of a divided surface along and one up, modelled lying flat: points 1, 2, 3 along its base and
/// 4, 5, 6 back along its top (each oriented to its host), a spline through each row and the surface lofted between them. On a
/// curved surface its rows bend through their three nodes.
pub fn six_point_panel() -> Definition {
    let rows = [
        (1, [0., 0., 0.]),
        (2, [1200., 0., 0.]),
        (3, [2400., 0., 0.]),
        (4, [2400., 1200., 0.]),
        (5, [1200., 1200., 0.]),
        (6, [0., 1200., 0.]),
    ];
    let mut nodes: Vec<Node> = rows.into_iter().map(|(n, at)| placement(n, at, OrientsTo::Host)).collect();
    nodes.push(node("base", Operation::Spline { points: names(&["p1", "p2", "p3"]), closed: false }));
    nodes.push(node("top", Operation::Spline { points: names(&["p6", "p5", "p4"]), closed: false }));
    nodes.push(node("panel", Operation::Loft { profiles: chains(&["base", "top"]) }));
    Definition { nodes, ..Definition::default() }
}

/// A nine-point panel, two cells of a divided surface each way, modelled lying flat: points 1 to 8 round its border from a
/// corner (1, 2, 3 along its base, 4 halfway up its far side, 5, 6, 7 back along its top, 8 halfway down the near side) and 9 in
/// its middle, each oriented to its host; a spline through each of its three rows and the surface lofted through them, smooth
/// both ways. On a curved surface it bends through its nine nodes.
pub fn nine_point_panel() -> Definition {
    let points = [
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
    let mut nodes: Vec<Node> = points.into_iter().map(|(n, at)| placement(n, at, OrientsTo::Host)).collect();
    nodes.push(node("base", Operation::Spline { points: names(&["p1", "p2", "p3"]), closed: false }));
    nodes.push(node("middle", Operation::Spline { points: names(&["p8", "p9", "p4"]), closed: false }));
    nodes.push(node("top", Operation::Spline { points: names(&["p7", "p6", "p5"]), closed: false }));
    nodes.push(node("panel", Operation::Loft { profiles: chains(&["base", "middle", "top"]) }));
    Definition { nodes, ..Definition::default() }
}

/// How far in a frame's members reach from the panel's border, how deep they are square to it, how far in the glass begins
/// and how thick it is, mm.
const FRAME_WIDTH: f64 = 60.;
const FRAME_DEPTH: f64 = 100.;
const GLASS_INSET: f64 = 50.;
const GLASS: f64 = 24.;

/// Which way is in from each corner of a four-point panel, along its points' X and Y: from point 1 along X to 2, up Y to 3.
const INWARD: [(f64, f64); 4] = [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)];

/// The four placement points of a framed panel, 1200 by 900 lying flat, each square to its host with its X along the panel.
fn framed_corners() -> Vec<Node> {
    let at = [[0., 0., 0.], [1200., 0., 0.], [1200., 900., 0.], [0., 900., 0.]];
    at.into_iter().zip(1..).map(|(o, n)| placement(n, o, OrientsTo::HostZThenInstance)).collect()
}

/// A four-point framed panel made of lofts between closed polylines through points offset from its placement points, as one
/// is made in Revit: at each corner a section of the frame, a polyline round four points (its outer edge and its inner one,
/// above and below the panel, square to the surface under the corner), the inner ones along the corner's diagonal so the
/// members meet mitred; each member lofted between its two corners' sections; the glass lofted between a polyline round
/// four points above the panel and one round four below. Its points are oriented with Z their host's (square to the surface)
/// and X the panel's.
pub fn frame_panel_loft() -> Definition {
    let mut nodes = framed_corners();
    let (w, h, g) = (FRAME_WIDTH, FRAME_DEPTH / 2., GLASS / 2.);
    for (i, (sx, sy)) in (1..=4).zip(INWARD) {
        let p = format!("p{i}");
        nodes.push(offset(&format!("o{i}t"), &p, [0., 0., h]));
        nodes.push(offset(&format!("n{i}t"), &p, [sx * w, sy * w, h]));
        nodes.push(offset(&format!("n{i}b"), &p, [sx * w, sy * w, -h]));
        nodes.push(offset(&format!("o{i}b"), &p, [0., 0., -h]));
        nodes.push(offset(&format!("g{i}t"), &p, [sx * GLASS_INSET, sy * GLASS_INSET, g]));
        nodes.push(offset(&format!("g{i}b"), &p, [sx * GLASS_INSET, sy * GLASS_INSET, -g]));
        let corner = [format!("o{i}t"), format!("n{i}t"), format!("n{i}b"), format!("o{i}b")];
        nodes.push(node(&format!("s{i}"), Operation::Polyline { points: corner.to_vec(), closed: true }));
    }
    for i in 1..=4 {
        nodes.push(node(
            &format!("member{i}"),
            Operation::Loft { profiles: vec![format!("s{i}").into(), format!("s{}", i % 4 + 1).into()] },
        ));
    }
    nodes.push(node("glass top", Operation::Polyline { points: names(&["g1t", "g2t", "g3t", "g4t"]), closed: true }));
    nodes.push(node("glass bottom", Operation::Polyline { points: names(&["g1b", "g2b", "g3b", "g4b"]), closed: true }));
    nodes.push(node("glass", Operation::Loft { profiles: chains(&["glass top", "glass bottom"]) }));
    Definition { nodes, ..Definition::default() }
}

/// The profile [`frame_panel_sweep`] loads: its frame's section, `FRAME_WIDTH` in from the path (along the profile's x) and
/// `FRAME_DEPTH` deep about it (along its y).
pub fn frame_profile() -> LoadedProfile {
    let (w, h) = (FRAME_WIDTH, FRAME_DEPTH / 2.);
    LoadedProfile { name: "Frame 60x100".into(), rings: vec![vec![[0., -h], [w, -h], [w, h], [0., h]]] }
}

/// A four-point framed panel made of a sweep and an extrusion: the frame a loaded profile ([`frame_profile`]) swept round the
/// closed polyline through its placement points, square to the surface under each and mitred at the corners; the glass a
/// polyline round four points inside the frame extruded through it. Its points are oriented with Z their host's and X the
/// panel's.
pub fn frame_panel_sweep() -> Definition {
    let mut nodes = framed_corners();
    for (i, (sx, sy)) in (1..=4).zip(INWARD) {
        nodes.push(offset(&format!("g{i}"), &format!("p{i}"), [sx * GLASS_INSET, sy * GLASS_INSET, -GLASS / 2.]));
    }
    nodes.push(node("border", Operation::Polyline { points: names(&["p1", "p2", "p3", "p4"]), closed: true }));
    nodes.push(node("frame", Operation::Sweep { path: "border".into(), profile: frame_profile().name, section: None }));
    nodes.push(node("glass outline", Operation::Polyline { points: names(&["g1", "g2", "g3", "g4"]), closed: true }));
    nodes.push(node("glass", Operation::Extrude { chain: "glass outline".into(), distance: Expr::Number(GLASS), direction: None }));
    Definition { nodes, profiles: vec![frame_profile()], ..Definition::default() }
}
