//! Curves joined into chains: lines that meet end to end make one profile, whichever way each was drawn, and the forms made of
//! one curve each build exactly what they built before.
use super::*;

/// Each form of `d`, evaluated where the family has its points: its id, topology and a hash of its vertices' exact bits.
fn fingerprints(d: &Definition) -> Vec<String> {
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    assert!(!r.failed(), "{:?}", r.diagnostics);
    r.order
        .iter()
        .filter_map(|id| match r.values.get(id) {
            Some(Evaluated::Form { mesh, .. }) => {
                let mut hash = 0xcbf29ce484222325u64;
                for bits in mesh.vertices.iter().flatten().map(|v| v.to_bits()) {
                    for byte in bits.to_le_bytes() {
                        hash ^= u64::from(byte);
                        hash = hash.wrapping_mul(0x100000001b3);
                    }
                }
                Some(format!("{id} {} {hash:016x}", mesh.topology()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn forms_of_one_curve_each_build_the_meshes_they_built_before() {
    let all: Vec<String> = [four_point_panel(), six_point_panel(), nine_point_panel(), frame_panel_loft(), frame_panel_sweep()]
        .iter()
        .flat_map(fingerprints)
        .collect();
    // As the code before chains built them (their topology, and every coordinate to the bit).
    let expected = vec![
        "panel mesh-31b356203717202c ada3af70345bc407",
        "panel mesh-0c2c340d63155407 c64b926b15b7ce67",
        "panel mesh-3d5848edb7634a96 c31ba42c5a7492a5",
        "member1 mesh-3a56db42f688f881 8df1e36b35a8af05",
        "member2 mesh-8b84ee4ecea9aa21 ceef4ae63fa35ec5",
        "member3 mesh-46fe551514fb13c1 d13d0db561402625",
        "member4 mesh-f5d042093cda6221 aeb68301397509e5",
        "glass mesh-f5d042093cda6221 ce6c47bc7c7965e5",
        "frame mesh-d7d7c582362be795 5343c72ee222055d",
        "glass mesh-2e741bb40986bfe1 7037f8e4d28b43e5",
    ];
    assert_eq!(all, expected, "{all:#?}");
}

fn evaluated(d: &Definition) -> Evaluation {
    d.evaluate(&BTreeMap::new(), &d.preview)
}

fn mesh_of(d: &Definition, id: &str) -> Mesh {
    let r = evaluated(d);
    assert!(!r.failed(), "{:?}", r.diagnostics);
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => mesh.clone(),
        other => panic!("`{id}` is no form: {other:?}"),
    }
}

/// Lines from each point to the next, round to the first: `from` and `to` of each as given.
fn lines(d: &mut Definition, ends: &[(usize, usize)], points: &[String]) -> Vec<String> {
    ends.iter().map(|(a, b)| d.add_chain(&[points[*a].clone(), points[*b].clone()], false).unwrap()).collect()
}

/// Points at `at` and four lines round them, each from one to the next.
fn square(d: &mut Definition, at: [P3; 4]) -> (Vec<String>, Vec<String>) {
    let points: Vec<String> = at.iter().map(|p| d.add_point(*p)).collect();
    let lines = lines(d, &[(0, 1), (1, 2), (2, 3), (3, 0)], &points);
    (points, lines)
}

const FLAT: [P3; 4] = [[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.], [0., 800., 0.]];

#[test]
fn four_lines_that_share_their_points_close_into_a_loop_extruded_as_the_closed_polyline_is() {
    let mut d = Definition::default();
    let (points, lines) = square(&mut d, FLAT);
    let groups = chain::groups(&lines, &evaluated(&d)).unwrap();
    assert_eq!(groups.len(), 1);
    assert!(groups[0].closed && groups[0].gap.is_none(), "{groups:?}");
    assert_eq!(groups[0].curves, lines);
    let made = d.add_extrusion(&lines, 200., false).unwrap();
    assert_eq!(made.len(), 1);
    let joined = mesh_of(&d, &made[0]);
    assert!(joined.closed);
    assert!((joined.signed_volume().abs() - 1000. * 800. * 200.).abs() < 1., "{}", joined.signed_volume());
    // The same as a closed polyline through the same points makes.
    let mut p = Definition::default();
    let ids: Vec<String> = FLAT.iter().map(|at| p.add_point(*at)).collect();
    let outline = p.add_chain(&ids, true).unwrap();
    let solid = p.add_extrusion(std::slice::from_ref(&outline), 200., false).unwrap();
    let alone = mesh_of(&p, &solid[0]);
    assert_eq!(joined, alone);
    assert_eq!(d.nodes.iter().find(|n| n.id == made[0]).unwrap().name, "Extrusion");
    let _ = points;
}

#[test]
fn lines_drawn_either_way_round_are_walked_from_the_first_given() {
    let mut d = Definition::default();
    let points: Vec<String> = FLAT.iter().map(|p| d.add_point(*p)).collect();
    // a→b, c→b, c→d, a→d: two of them drawn against the loop.
    let l = lines(&mut d, &[(0, 1), (2, 1), (2, 3), (0, 3)], &points);
    let given = [l[2].clone(), l[0].clone(), l[3].clone(), l[1].clone()];
    let r = evaluated(&d);
    let curve = chain::join(&given, &r).unwrap();
    assert!(curve.closed && !curve.spline && !curve.bezier);
    let origins: Vec<P3> = curve.controls.iter().map(|f| f.origin).collect();
    assert_eq!(origins, vec![FLAT[2], FLAT[3], FLAT[0], FLAT[1]], "from c, along c→d as drawn");
    let made = d.add_extrusion(&given, 300., false).unwrap();
    let m = mesh_of(&d, &made[0]);
    assert!((m.signed_volume().abs() - 1000. * 800. * 300.).abs() < 1.);
    // An open run is walked from its free end nearer the first curve given.
    let open = [l[1].clone(), l[0].clone()];
    let curve = chain::join(&open, &r).unwrap();
    assert!(!curve.closed);
    assert_eq!(curve.controls.iter().map(|f| f.origin).collect::<Vec<_>>(), vec![FLAT[2], FLAT[1], FLAT[0]]);
}

#[test]
fn ends_that_meet_only_by_position_join_within_a_hundredth_of_a_millimetre() {
    let mut d = Definition::default();
    let mut lines = Vec::new();
    for k in 0..4 {
        let (a, b) = (FLAT[k], FLAT[(k + 1) % 4]);
        // Each line's start five thousandths of a millimetre off the last one's end.
        let a = [a[0] + 0.004, a[1] - 0.003, a[2]];
        let pa = d.add_point(a);
        let pb = d.add_point(b);
        lines.push(d.add_chain(&[pa, pb], false).unwrap());
    }
    let groups = chain::groups(&lines, &evaluated(&d)).unwrap();
    assert_eq!(groups.len(), 1);
    assert!(groups[0].closed);
    let made = d.add_extrusion(&lines, 100., false).unwrap();
    let m = mesh_of(&d, &made[0]);
    assert!(m.closed && (m.signed_volume().abs() - 1000. * 800. * 100.).abs() < 100.);
}

#[test]
fn a_gap_of_a_millimetre_is_refused_saying_where() {
    let mut d = Definition::default();
    let points: Vec<String> = FLAT.iter().map(|p| d.add_point(*p)).collect();
    let apart = d.add_point([1., 0., 0.]);
    // The last line ends a millimetre short of the first one's start.
    let mut l = lines(&mut d, &[(0, 1), (1, 2), (2, 3)], &points);
    l.push(d.add_chain(&[points[3].clone(), apart], false).unwrap());
    let groups = chain::groups(&l, &evaluated(&d)).unwrap();
    assert_eq!(groups.len(), 1);
    assert!(!groups[0].closed);
    let gap = groups[0].gap.unwrap();
    assert!((gap.distance - 1.).abs() < 1e-9 && (gap.at[0] - 0.5).abs() < 1e-9, "{gap:?}");
    let before = d.clone();
    let e = d.add_patch(&l).unwrap_err();
    assert!(e.contains("gap of 1 mm") && e.contains("(0.5, 0, 0)"), "{e}");
    assert_eq!(d, before, "nothing made");
    let e = d.add_extrusion(&l, 100., true).unwrap_err();
    assert!(e.contains("void"), "{e}");
    let one = d.add_patch(&l[..1]).unwrap_err();
    assert!(one.contains("open"), "{one}");
    // Joined for one operation, two runs apart say where they come nearest.
    let r = evaluated(&d);
    let e = chain::join(&[l[0].clone(), l[2].clone()], &r).unwrap_err();
    assert!(e.contains("gap of 800 mm"), "{e}");
}

#[test]
fn three_curves_meeting_at_one_place_are_a_branch() {
    let mut d = Definition::default();
    let points: Vec<String> = FLAT.iter().map(|p| d.add_point(*p)).collect();
    let l = lines(&mut d, &[(0, 1), (0, 2), (0, 3)], &points);
    let e = d.add_extrusion(&l, 100., false).unwrap_err();
    assert!(e.contains("branch") && e.contains(&l[0]) && e.contains("(0, 0, 0)"), "{e}");
    assert!(chain::join(&l, &evaluated(&d)).is_err());
}

#[test]
fn two_separate_loops_make_two_extrusions_and_a_loft_between_them() {
    let mut d = Definition::default();
    let (_, low) = square(&mut d, FLAT);
    let (_, high) = square(&mut d, FLAT.map(|p| [p[0], p[1], 1000.]));
    let all: Vec<String> = low.iter().chain(&high).cloned().collect();
    let mut v = d.clone();
    let void = v.add_loft(&all, true).unwrap();
    assert_eq!(v.nodes.iter().find(|n| n.id == void).unwrap().name, "Void loft");
    let mut e = d.clone();
    let made = e.add_extrusion(&all, 50., false).unwrap();
    assert_eq!(made.len(), 2);
    for id in &made {
        assert!(mesh_of(&e, id).closed);
    }
    let loft = d.add_loft(&all, false).unwrap();
    let m = mesh_of(&d, &loft);
    assert!(m.closed && (m.signed_volume().abs() - 1000. * 800. * 1000.).abs() < 1., "{}", m.signed_volume());
    assert_eq!(d.nodes.iter().find(|n| n.id == loft).unwrap().name, "Loft");
    let Operation::Loft { profiles } = &d.nodes.iter().find(|n| n.id == loft).unwrap().operation else { panic!() };
    assert_eq!(profiles, &vec![Chain(low.clone()), Chain(high.clone())]);
    assert!(d.add_loft(&low, false).is_err(), "one profile is no loft");
    let apart = [d.add_point([5000., 0., 0.]), d.add_point([6000., 0., 0.])];
    let line = d.add_chain(&apart, false).unwrap();
    let mixed: Vec<String> = low.iter().cloned().chain([line]).collect();
    assert!(d.add_loft(&mixed, false).unwrap_err().contains("all closed or all open"));
}

#[test]
fn an_open_chain_extrudes_to_an_open_surface() {
    let mut d = Definition::default();
    let points: Vec<String> = FLAT.iter().map(|p| d.add_point(*p)).collect();
    let l = lines(&mut d, &[(0, 1), (1, 2)], &points);
    let made = d.add_extrusion(&l, 300., false).unwrap();
    let m = mesh_of(&d, &made[0]);
    assert!(!m.closed);
    assert_eq!(m.faces.len(), 4, "two sides, no caps");
    assert!((m.area() - (1000. + 800.) * 300.).abs() < 1e-6, "{}", m.area());
    assert!(m.vertices.iter().all(|p| p[2].abs() < 1e-9 || (p[2].abs() - 300.).abs() < 1e-9), "square to the plane of the lines");
    // One straight line: up from where it was drawn.
    let one = d.add_extrusion(&l[..1], 300., false).unwrap();
    let m = mesh_of(&d, &one[0]);
    assert!(!m.closed && (m.area() - 1000. * 300.).abs() < 1e-6);
    let before = d.clone();
    assert!(d.add_extrusion(&l, 300., true).unwrap_err().contains("void"));
    assert!(d.add_extrusion(&l, f64::NAN, false).is_err());
    assert!(d.add_extrusion(&l, 0., false).is_err());
    assert_eq!(d, before);
}

#[test]
fn four_lines_round_a_warped_loop_make_a_patch_through_their_points() {
    let mut d = Definition::default();
    let warped = [[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 300.], [0., 1000., 0.]];
    let (_, l) = square(&mut d, warped);
    let made = d.add_patch(&l).unwrap();
    assert_eq!(made.len(), 1);
    let m = mesh_of(&d, &made[0]);
    assert_eq!(&m.vertices[..4], &warped[..], "its corners the points, in their order");
    assert_eq!(m.faces.len(), 2 * 8 * 8, "the curved surface the corners span");
    assert_eq!(d.nodes.iter().find(|n| n.id == made[0]).unwrap().name, "Patch");
}

#[test]
fn create_form_of_four_lines_is_one_solid_not_a_loft() {
    let mut d = Definition::default();
    let (_, l) = square(&mut d, FLAT);
    let form = d.create_form(&l, 200., false).unwrap();
    let node = d.nodes.iter().find(|n| n.id == form).unwrap();
    assert!(matches!(&node.operation, Operation::Extrude { chain, .. } if chain.ids() == l.as_slice()));
    let m = mesh_of(&d, &form);
    assert!(m.closed && (m.signed_volume().abs() - 1000. * 800. * 200.).abs() < 1.);
}

#[test]
fn chains_of_several_curves_are_lists_in_a_file_and_old_files_still_read() {
    let mut d = Definition::default();
    let (_, low) = square(&mut d, FLAT);
    let (_, high) = square(&mut d, FLAT.map(|p| [p[0], p[1], 600.]));
    let outline = {
        let ids: Vec<String> = FLAT.iter().map(|p| d.add_point([p[0], p[1], 2000.])).collect();
        d.add_chain(&ids, true).unwrap()
    };
    d.add_extrusion(&low, 100., false).unwrap();
    d.nodes.push(Node {
        id: "mixed".into(),
        name: "Loft".into(),
        operation: Operation::Loft { profiles: vec![Chain(high.clone()), outline.as_str().into()] },
        appearance: Appearance::default(),
    });
    let json = serde_json::to_value(&d).unwrap();
    let ops: Vec<&serde_json::Value> = json["nodes"].as_array().unwrap().iter().map(|n| &n["operation"]).collect();
    let extrude = ops.iter().find(|o| o["kind"] == "extrude").unwrap();
    assert!(extrude["chain"].is_array(), "{extrude}");
    let loft = ops.iter().find(|o| o["kind"] == "loft").unwrap();
    assert!(loft["profiles"][0].is_array() && loft["profiles"][1].is_string(), "{loft}");
    let back: Definition = serde_json::from_value(json).unwrap();
    assert_eq!(back, d);
    // A file from before chains: one id a string, and so it is written again.
    let old: Operation = serde_json::from_value(serde_json::json!({"kind": "extrude", "chain": "outline", "distance": 60})).unwrap();
    assert_eq!(old, Operation::Extrude { chain: "outline".into(), distance: Expr::Number(60.), direction: None });
    assert_eq!(serde_json::to_value(&old).unwrap()["chain"], "outline");
    let old: Operation = serde_json::from_value(serde_json::json!({"kind": "loft", "profiles": ["a", "b"]})).unwrap();
    assert_eq!(old, Operation::Loft { profiles: vec!["a".into(), "b".into()] });
    let old: Operation = serde_json::from_value(serde_json::json!({"kind": "sweep", "path": "border", "profile": "P"})).unwrap();
    assert_eq!(serde_json::to_value(&old).unwrap()["path"], "border");
    assert!(serde_json::from_value::<Operation>(serde_json::json!({"kind": "patch", "chain": 3})).is_err());
    assert!(serde_json::from_value::<Operation>(serde_json::json!({"kind": "patch", "chain": [["a"]]})).is_err());
    assert!(serde_json::from_value::<Operation>(serde_json::json!({"kind": "patch", "chain": "a", "extra": 1})).is_err());
}

#[test]
fn hostile_chains_are_refused_without_breaking_anything() {
    let mut d = Definition::default();
    let (points, l) = square(&mut d, FLAT);
    let r = evaluated(&d);
    let before = d.clone();
    assert!(d.add_extrusion(&[], 100., false).is_err());
    assert!(d.add_patch(&[]).is_err());
    assert!(d.add_loft(&[], false).is_err());
    assert!(chain::join(&[], &r).is_err());
    let many = vec![l[0].clone(); 4097];
    assert!(d.add_extrusion(&many, 100., false).is_err());
    assert!(chain::join(&many, &r).is_err());
    assert!(chain::groups(&many, &r).is_err());
    assert!(d.add_patch(&[l[0].clone(), l[0].clone()]).unwrap_err().contains("twice"));
    assert!(d.add_extrusion(&["nothing".into()], 100., false).is_err());
    assert!(d.add_extrusion(&[points[0].clone()], 100., false).is_err(), "a point is no curve");
    assert!(d.add_extrusion(&[l[0].clone()], 1e300, false).is_err());
    assert_eq!(d, before);
    // A chain naming a form, and one through a point on its own form: refused by the check, and evaluated without a panic.
    let form = d.add_extrusion(&l, 100., false).unwrap().remove(0);
    let before = d.clone();
    assert!(d.add_extrusion(std::slice::from_ref(&form), 100., false).is_err());
    assert!(d.add_patch(&[l[0].clone(), form.clone()]).is_err());
    assert_eq!(d, before);
    let mut bad = d.clone();
    bad.nodes.push(Node {
        id: "self".into(),
        name: String::new(),
        operation: Operation::Patch { chain: Chain(vec![l[0].clone(), form.clone()]) },
        appearance: Appearance::default(),
    });
    let r = evaluated(&bad);
    assert!(r.diagnostics.iter().any(|x| x.node == "self" && !x.warning), "{:?}", r.diagnostics);
    let mut cycle = d.clone();
    cycle.nodes.push(Node {
        id: "on".into(),
        name: String::new(),
        operation: Operation::Point {
            host: Host::Vertex { form: "loop".into(), topology: String::new(), vertex: 0 },
            transform: Transform::default(),
        },
        appearance: Appearance::default(),
    });
    let back = cycle.add_chain(&["on".into(), points[1].clone()], false).unwrap();
    cycle.nodes.push(Node {
        id: "loop".into(),
        name: String::new(),
        operation: Operation::Extrude { chain: Chain(vec![back, l[1].clone()]), distance: Expr::Number(10.), direction: None },
        appearance: Appearance::default(),
    });
    assert!(cycle.check().unwrap_err().contains("cycle"));
    assert!(evaluated(&cycle).failed());
    for chain in [Chain(vec![]), Chain(vec![l[0].clone(), l[0].clone()])] {
        let mut odd = d.clone();
        odd.nodes.push(Node {
            id: "odd".into(),
            name: String::new(),
            operation: Operation::Patch { chain },
            appearance: Appearance::default(),
        });
        assert!(odd.check().is_err());
        assert!(evaluated(&odd).failed());
    }
}

#[test]
fn a_sweep_round_four_lines_is_the_sweep_round_the_closed_polyline_through_their_points() {
    let polyline = frame_panel_sweep();
    let mut lines = polyline.clone();
    let ids: Vec<String> = (1..=4).map(|i| lines.add_chain(&[format!("p{i}"), format!("p{}", i % 4 + 1)], false).unwrap()).collect();
    let Some(Node { operation: Operation::Sweep { path, .. }, .. }) = lines.nodes.iter_mut().find(|n| n.id == "frame") else {
        panic!("the sample has its frame")
    };
    *path = Chain(ids);
    lines.check().unwrap();
    assert_eq!(mesh_of(&lines, "frame"), mesh_of(&polyline, "frame"));
}

/// A point at `at` raised by the family parameter `height` (its offset up a formula of it).
fn raised(d: &mut Definition, at: P3, height: &str) -> String {
    let id = d.add_point(at);
    if let Some(Node { operation: Operation::Point { transform, .. }, .. }) = d.nodes.iter_mut().find(|n| n.id == id) {
        transform.offset[2] = Expr::Formula(height.into());
    }
    id
}

#[test]
fn forms_of_curves_through_points_a_parameter_places_are_made_with_the_types_values() {
    let mut d = Definition::default();
    let a = d.add_point([0., 0., 0.]);
    let b = d.add_point([1000., 0., 0.]);
    let c = raised(&mut d, [1000., 0., 0.], "Height");
    let e = raised(&mut d, [0., 0., 0.], "Height");
    let outline = d.add_chain(&[a, b, c, e], true).unwrap();
    let values = BTreeMap::from([("Height".to_string(), Val::Number(500.))]);
    let mesh = |d: &Definition, id: &str| {
        let r = d.evaluate(&values, &d.preview);
        assert!(!r.failed(), "{:?}", r.diagnostics);
        match r.values.get(id) {
            Some(Evaluated::Form { mesh, .. }) => mesh.clone(),
            other => panic!("`{id}` is no form: {other:?}"),
        }
    };
    let curves = std::slice::from_ref(&outline);
    // Without the type's values the points don't evaluate, so the old calls refuse it.
    let before = d.clone();
    assert!(d.add_extrusion(curves, 200., false).is_err());
    assert_eq!(d, before);
    let made = d.add_extrusion_in(&values, Frame::default(), curves, 200., false).unwrap();
    let m = mesh(&d, &made[0]);
    assert!(m.closed && (m.signed_volume().abs() - 1000. * 500. * 200.).abs() < 1., "{}", m.signed_volume());
    let mut f = before.clone();
    let form = f.create_form_in(&values, Frame::default(), curves, 200., false).unwrap();
    assert!((mesh(&f, &form).signed_volume().abs() - 1000. * 500. * 200.).abs() < 1.);
    let mut p = before.clone();
    let patch = p.add_patch_in(&values, Frame::default(), curves).unwrap();
    assert!((mesh(&p, &patch[0]).area() - 1000. * 500.).abs() < 1e-6);
    // A loft from it to the same outline a metre on, a sweep of it along a rail and a revolve of it about its bottom edge.
    let mut l = before.clone();
    let far: Vec<String> = [[0., 1000., 0.], [1000., 1000., 0.]].iter().map(|at| l.add_point(*at)).collect();
    let up = [raised(&mut l, [1000., 1000., 0.], "Height"), raised(&mut l, [0., 1000., 0.], "Height")];
    let other = l.add_chain(&[far[0].clone(), far[1].clone(), up[0].clone(), up[1].clone()], true).unwrap();
    let loft = l.add_loft_in(&values, Frame::default(), &[outline.clone(), other], false).unwrap();
    assert!((mesh(&l, &loft).signed_volume().abs() - 1000. * 500. * 1000.).abs() < 1.);
    let mut s = before.clone();
    let rail = [s.add_point([500., 0., 250.]), s.add_point([500., 2000., 250.])];
    let rail = s.add_chain(&rail, false).unwrap();
    let swept = s.add_sweep_section_in(&values, Frame::default(), &[rail], curves, false).unwrap();
    assert!((mesh(&s, &swept).signed_volume().abs() - 1000. * 500. * 2000.).abs() < 1.);
    let mut v = before.clone();
    // Its axis in its plane, below it.
    let axis = [v.add_point([0., 0., -100.]), v.add_point([1000., 0., -100.])];
    let axis = v.add_chain(&axis, false).unwrap();
    assert!(v.add_revolve(curves, &axis, false).is_err());
    v.add_revolve_in(&values, Frame::default(), curves, &axis, false).unwrap();
    // The old calls still work where no parameter places a point.
    let mut plain = Definition::default();
    let (_, l) = square(&mut plain, FLAT);
    assert!(plain.add_extrusion(&l, 100., false).is_ok());
    assert!(plain.create_form(&l, 100., false).is_ok());
}

#[test]
fn open_profiles_of_a_loft_run_the_way_their_first_curve_was_drawn() {
    let mut d = Definition::default();
    let line = |d: &mut Definition, a: P3, b: P3| {
        let ends = [d.add_point(a), d.add_point(b)];
        d.add_chain(&ends, false).unwrap()
    };
    let l1 = line(&mut d, [0., 0., 0.], [500., 0., 0.]);
    let l2 = line(&mut d, [500., 0., 0.], [1000., 0., 0.]);
    let m1 = line(&mut d, [0., 0., 1000.], [500., 0., 1000.]);
    let m2 = line(&mut d, [500., 0., 1000.], [1000., 0., 1000.]);
    let loft = d.add_loft(&[l1.clone(), l2.clone(), m2.clone(), m1.clone()], false).unwrap();
    let m = mesh_of(&d, &loft);
    assert!((m.area() - 1000. * 1000.).abs() < 1e-6, "no bowtie: {}", m.area());
    let sides: Vec<f64> = m
        .faces
        .iter()
        .map(|f| {
            let [a, b, c] = f.map(|i| m.vertices[i]);
            crate::view3d::cross(sub(b, a), sub(c, a))[1]
        })
        .collect();
    assert!(sides.iter().all(|s| *s > 0.) || sides.iter().all(|s| *s < 0.), "a fold: {sides:?}");
    // Each open run runs as its first curve given was drawn, whichever way the others were.
    let r = evaluated(&d);
    let along = |ids: &[String]| chain::join(ids, &r).unwrap().controls.iter().map(|f| f.origin[0]).collect::<Vec<_>>();
    assert_eq!(along(&[m2.clone(), m1.clone()]), vec![0., 500., 1000.]);
    assert_eq!(along(&[l2.clone(), l1.clone()]), vec![0., 500., 1000.]);
    let back = line(&mut d, [1000., 0., 0.], [500., 0., 0.]);
    let r = evaluated(&d);
    let along = |ids: &[String]| chain::join(ids, &r).unwrap().controls.iter().map(|f| f.origin[0]).collect::<Vec<_>>();
    assert_eq!(along(&[l1.clone(), back.clone()]), vec![0., 500., 1000.], "drawn against it, still joined");
    assert_eq!(along(&[back.clone(), l1.clone()]), vec![1000., 500., 0.]);
    assert_eq!(along(std::slice::from_ref(&back)), vec![1000., 500.], "one curve as it is");
}

#[test]
fn a_loft_of_more_than_64_profiles_is_refused_when_made_and_a_files_is_a_diagnostic() {
    let mut d = Definition::default();
    let profiles: Vec<Chain> = (0..65)
        .map(|k| {
            let ends = [d.add_point([0., 0., 10. * k as f64]), d.add_point([100., 0., 10. * k as f64])];
            Chain::from(d.add_chain(&ends, false).unwrap())
        })
        .collect();
    let ids: Vec<String> = profiles.iter().flat_map(|c| c.ids().to_vec()).collect();
    let before = d.clone();
    assert!(d.add_loft(&ids, false).unwrap_err().contains("at most 64 profiles"));
    assert_eq!(d, before);
    d.nodes.push(Node {
        id: "loft".into(),
        name: String::new(),
        operation: Operation::Loft { profiles },
        appearance: Appearance::default(),
    });
    // A file an older version saved with such a loft still reads: the form fails where it is evaluated, before any chain is joined.
    assert_eq!(d.check(), Ok(()));
    let r = evaluated(&d);
    assert!(r.diagnostics.iter().any(|x| x.node == "loft" && x.message.contains("at most 64 profiles")), "{:?}", r.diagnostics);
}

#[test]
fn a_sweep_of_neither_profile_nor_section_says_so_in_one_line() {
    let mut d = Definition::default();
    let ends = [d.add_point([0., 0., 0.]), d.add_point([1000., 0., 0.])];
    let rail = d.add_chain(&ends, false).unwrap();
    d.nodes.push(Node {
        id: "sweep".into(),
        name: String::new(),
        operation: Operation::Sweep { path: rail.into(), profile: String::new(), section: None },
        appearance: Appearance::default(),
    });
    let e = d.check().unwrap_err();
    assert!(e.contains("no profile") && !e.contains("  "), "{e}");
}
