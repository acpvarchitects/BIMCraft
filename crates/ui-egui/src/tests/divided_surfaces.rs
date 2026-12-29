//! Divided surfaces in the window, as in Revit: Divide Surface on the Massing tab divides the side faces of the mass selected;
//! Nodes on the Modify tab shows a surface's nodes; in the 3D view an adaptive panel's points clicked on nodes stand on them,
//! square to the face and out of the mass; Repeat fills the grid with copies of the panel.
use super::*;
use bimcraft_core::adaptive::divided::{DividedSurface, Grid, PointHost};

/// A mass 6 m by 4 m and 9 m tall and the four-point panel, on a screen wide enough for the 3D view.
fn tower() -> (Harness<'static, BimApp>, Id) {
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    let s = &mut h.state_mut().session;
    let mass = s.execute("mass", &json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "height": 9000})).unwrap()["id"]
        .as_u64()
        .unwrap();
    s.execute("family", &json!({"name": "Panel", "types": {"A": {}}, "adaptive": bimcraft_core::adaptive::four_point_panel()})).unwrap();
    h.run();
    (h, mass)
}

fn surfaces(h: &Harness<BimApp>) -> Vec<(Id, DividedSurface)> {
    let m = &h.state().session.model;
    m.elements
        .iter()
        .filter_map(|(id, e)| match e {
            Element::DividedSurface(d) => Some((*id, d.clone())),
            _ => None,
        })
        .collect()
}

/// The south face divided six along and nine up, its nodes shown.
fn south(h: &mut Harness<BimApp>, mass: Id) -> Id {
    let made = h
        .state_mut()
        .session
        .execute("divide_surface", &json!({"mass": mass, "faces": [0], "u": {"number": 6}, "v": {"number": 9}, "nodes": true}));
    h.run();
    made.unwrap()["ids"][0].as_u64().unwrap()
}

fn grid(h: &Harness<BimApp>, surface: Id) -> Grid {
    let m = &h.state().session.model;
    let Some(Element::DividedSurface(d)) = m.elements.get(surface) else { panic!("a divided surface") };
    Grid::of(m, d).unwrap()
}

fn panels(h: &Harness<BimApp>) -> Vec<Id> {
    let m = &h.state().session.model;
    m.elements.iter().filter(|(_, e)| matches!(e, Element::Component(_))).map(|(id, _)| *id).collect()
}

#[test]
fn divide_surface_divides_the_side_faces_of_the_mass_selected_once() {
    let (mut h, mass) = tower();
    h.state_mut().selection = vec![mass];
    press(&mut h, "Massing");
    press(&mut h, "Divide Surface");
    let made = surfaces(&h);
    assert_eq!(made.iter().map(|(_, d)| d.face).collect::<Vec<_>>(), [0, 1, 2, 3], "{}", h.state().status.text);
    assert!(made.iter().all(|(_, d)| !d.nodes && d.u.number == 10 && d.v.number == 10), "ten by ten, its nodes not shown");
    assert_eq!(h.state().session.history().last().copied(), Some("Divide Surface"));
    // Again: no face is left to divide, and it says so.
    press(&mut h, "Divide Surface");
    assert_eq!(surfaces(&h).len(), 4);
    assert!(h.state().status.text.contains("divided already"), "{}", h.state().status.text);
}

#[test]
fn divide_surface_is_one_undo_step_that_takes_back_every_face() {
    let (mut h, mass) = tower();
    h.state_mut().selection = vec![mass];
    let steps = h.state().session.history().len();
    press(&mut h, "Massing");
    press(&mut h, "Divide Surface");
    // A box's four faces are four surfaces, made by one click: one step.
    assert_eq!(surfaces(&h).len(), 4, "{}", h.state().status.text);
    assert_eq!(h.state().session.history().len(), steps + 1, "{:?}", h.state().session.history());
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    let left: Vec<usize> = surfaces(&h).iter().map(|(_, d)| d.face).collect();
    assert!(left.is_empty(), "one undo takes back all four faces, not just the last: {left:?} left");
}

#[test]
fn nodes_shows_a_divided_surfaces_nodes_and_hides_them_again() {
    let (mut h, mass) = tower();
    let surface = south(&mut h, mass);
    h.state_mut().session.execute("modify", &json!({"id": surface, "nodes": false})).unwrap();
    h.state_mut().selection = vec![surface];
    h.run();
    topmost(&mut h, "Modify");
    topmost(&mut h, "Nodes");
    let on = |h: &Harness<BimApp>| matches!(h.state().session.model.elements.get(surface), Some(Element::DividedSurface(d)) if d.nodes);
    assert!(on(&h), "{}", h.state().status.text);
    topmost(&mut h, "Nodes");
    assert!(!on(&h));
}

#[test]
fn a_panels_points_clicked_on_nodes_in_3d_stand_on_them_out_of_the_mass() {
    let (mut h, mass) = tower();
    let surface = south(&mut h, mass);
    press(&mut h, "Default 3D View");
    h.state_mut().component = Some(("Panel".into(), "A".into()));
    h.state_mut().set_tool(Tool::Component);
    h.run();
    let g = grid(&h, surface);
    let nodes = [(2, 3), (3, 3), (3, 4), (2, 4)];
    for (k, (u, v)) in nodes.iter().enumerate() {
        assert!(panels(&h).is_empty(), "nothing placed before the last point");
        let at = h.state().screen3(g.point(*u, *v).unwrap());
        click_at(&mut h, at);
        if k < 3 {
            assert_eq!(h.state().adaptive_hosts.len(), k + 1, "point {} on its node: {}", k + 1, h.state().status.text);
        }
    }
    let placed = panels(&h);
    assert_eq!(placed.len(), 1, "the fourth click places it: {}", h.state().status.text);
    let m = &h.state().session.model;
    let Some(Element::Component(c)) = m.elements.get(placed[0]) else { panic!("a component") };
    let hosts = &c.adaptive.as_ref().unwrap().hosts;
    let guid = m.guid(surface);
    for (n, (u, v)) in (1..).zip(nodes) {
        assert_eq!(hosts.get(&n), Some(&PointHost::Node { surface: guid, u, v }), "point {n}");
    }
    for (n, f) in m.adaptive_points(c) {
        let (u, v) = nodes[n as usize - 1];
        let want = g.point(u, v).unwrap();
        assert!((0..3).all(|i| (f.origin[i] - want[i]).abs() < 1e-6), "point {n} at {:?}, its node at {want:?}", f.origin);
    }
    // The panel lies on the face, out of the mass: south of it.
    let ys: Vec<f64> = m.component_pieces(c).iter().flat_map(|p| p.tris.iter().flatten().map(|q| q[1]).collect::<Vec<_>>()).collect();
    assert!(ys.iter().all(|y| *y <= 1e-6) && ys.iter().any(|y| *y < -30.0), "{ys:?}");
    assert!(h.state().adaptive_hosts.is_empty() && h.state().adaptive_clicks.is_empty());
}

#[test]
fn a_point_clicked_on_a_node_stays_there_when_an_undo_takes_the_surface_and_the_panel_is_placed() {
    let (mut h, mass) = tower();
    let surface = south(&mut h, mass);
    press(&mut h, "Default 3D View");
    h.state_mut().component = Some(("Panel".into(), "A".into()));
    h.state_mut().set_tool(Tool::Component);
    h.run();
    let g = grid(&h, surface);
    let on = g.point(2, 3).unwrap();
    let at = h.state().screen3(on);
    click_at(&mut h, at);
    assert_eq!(h.state().adaptive_hosts.len(), 1, "on its node: {}", h.state().status.text);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert!(surfaces(&h).is_empty(), "the surface is undone: {}", h.state().status.text);
    assert_eq!((h.state().adaptive_clicks.len(), h.state().adaptive_hosts.len()), (1, 0));
    for (u, v) in [(3, 3), (3, 4), (2, 4)] {
        let at = h.state().screen3(g.point(u, v).unwrap());
        click_at(&mut h, at);
    }
    let placed = panels(&h);
    assert_eq!(placed.len(), 1, "the fourth click places it: {}", h.state().status.text);
    let m = &h.state().session.model;
    let Some(Element::Component(c)) = m.elements.get(placed[0]) else { panic!("a component") };
    let first = m.adaptive_points(c)[0].1.origin;
    assert!((0..3).all(|i| (first[i] - on[i]).abs() < 1e-6), "{first:?}, clicked at {on:?}");
}

#[test]
fn over_a_node_in_3d_the_next_point_shows_on_it_numbered_and_the_panel_follows_the_pointer() {
    let (mut h, mass) = tower();
    let surface = south(&mut h, mass);
    press(&mut h, "Default 3D View");
    h.state_mut().component = Some(("Panel".into(), "A".into()));
    h.state_mut().set_tool(Tool::Component);
    h.run();
    let g = grid(&h, surface);
    let nodes = [(2, 3), (3, 3), (3, 4), (2, 4)].map(|(u, v)| g.point(u, v).unwrap());
    for (k, node) in nodes.into_iter().enumerate() {
        let at = h.state().screen3(node);
        h.hover_at(at);
        h.run();
        let (shown, n) = h.state().place_preview.next.get().unwrap_or_else(|| panic!("point {} shown before its click", k + 1));
        assert_eq!(n, k as u32 + 1);
        assert!((0..3).all(|i| (shown[i] - node[i]).abs() < 1e-6), "point {n} shown at {shown:?}, its node at {node:?}");
        if k == 3 {
            // The panel stretched to the pointer: on the three nodes clicked and the one under the pointer, drawn see-through
            // over them, under the points clicked.
            let c = h.state().place_preview.component.borrow().clone().expect("the panel shown");
            let m = &h.state().session.model;
            for (n, f) in m.adaptive_points(&c) {
                let want = nodes[n as usize - 1];
                assert!(
                    (0..3).all(|i| (f.origin[i] - want[i]).abs() < 1e-6),
                    "point {n} of the panel shown at {:?}, not {want:?}",
                    f.origin
                );
            }
            assert!(h.state().place_preview.painted.get() > 0, "see-through");
            let reach = h.state().place_preview.reach.get().expect("drawn");
            for node in nodes {
                let s = h.state().screen3(node);
                assert!(reach.expand(4.0).contains(s), "the panel drawn, {reach:?}, reaches its node at {s:?}");
            }
            let shapes = super::adaptive_modelling::painted_shapes(&h);
            let shadow = crate::orbit::openings::SHADOW;
            let fill = egui::Color32::from_rgba_unmultiplied(shadow.r(), shadow.g(), shadow.b(), crate::orbit::openings::SHADOW_ALPHA);
            let ghost =
                shapes.iter().position(|s| matches!(s, egui::Shape::Mesh(m) if m.vertices.first().is_some_and(|v| v.color == fill)));
            let first = h.state().screen3(nodes[0]);
            let dot = shapes.iter().position(|s| matches!(s, egui::Shape::Circle(c) if c.radius == 4.0 && c.center.distance(first) < 0.5));
            assert!(matches!((ghost, dot), (Some(g), Some(d)) if g < d), "the panel under the point clicked: {ghost:?}, {dot:?}");
        }
        click_at(&mut h, at);
    }
    assert_eq!(panels(&h).len(), 1, "{}", h.state().status.text);
    // Off the view: nothing.
    h.hover_at(pos2(5., 5.));
    h.run();
    assert_eq!(h.state().place_preview.next.get(), None);
}

/// The 3D view looking north at the mass's south face from 30 degrees up, the ground before it in sight.
fn facing_south(h: &mut Harness<BimApp>) {
    let c = h.state().orbit.camera.unwrap();
    h.state_mut().orbit.camera = Some(bimcraft_core::view3d::Camera {
        azimuth: -90.,
        elevation: 30.,
        target: [3000., -1500., 2500.],
        scale: f64::from(c.height) / 16_000.,
        lens: None,
        ..c
    });
    h.run();
}

/// What the 3D view shows a click of the Component tool would make: the next adaptive point and its number, and the instance.
fn next_3d(h: &Harness<BimApp>) -> Option<([f64; 3], u32, bimcraft_core::model::Component)> {
    let (at, n) = h.state().place_preview.next.get()?;
    Some((at, n, h.state().place_preview.component.borrow().clone()?))
}

/// Whether the last frame drew a drawing tool's diamond (a point the click would take on a face) within 12 px of `at`.
fn diamond_near(h: &Harness<BimApp>, at: egui::Pos2) -> bool {
    super::adaptive_modelling::painted_shapes(h).iter().any(|s| match s {
        egui::Shape::Path(p) if p.closed && p.points.len() == 4 => {
            let mid = p.points.iter().fold(egui::Vec2::ZERO, |a, q| a + q.to_vec2()) / 4.0;
            mid.to_pos2().distance(at) < 12.0 && p.points.iter().all(|q| (q.distance(mid.to_pos2()) - 6.0).abs() < 0.01)
        }
        _ => false,
    })
}

#[test]
fn in_3d_the_next_point_goes_on_a_face_without_nodes_or_on_the_lowest_levels_plane_and_the_panel_takes_the_level_shown() {
    let (mut h, _) = tower();
    press(&mut h, "Default 3D View");
    facing_south(&mut h);
    h.state_mut().component = Some(("Panel".into(), "A".into()));
    h.state_mut().set_tool(Tool::Component);
    h.run();
    let level = h.state().session.model.levels()[0].0;
    // Two points on the mass's south face, where no surface is divided, and two on the ground before it, where nothing is.
    let points = [[2000., 0., 3000.], [4000., 0., 3000.], [4000., -3000., 0.], [2000., -3000., 0.]];
    let mut shown = Vec::new();
    for (k, p) in points.into_iter().enumerate() {
        let at = h.state().screen3(p);
        h.hover_at(at);
        h.run();
        let (q, n, c) = next_3d(&h).unwrap_or_else(|| panic!("point {} shown before its click", k + 1));
        assert_eq!(n, k as u32 + 1);
        assert!((0..3).all(|i| (q[i] - p[i]).abs() < 60.), "point {n} shown at {q:?}, the pointer over {p:?}");
        if p[2] == 0. {
            assert!(q[2].abs() < 1e-9, "on the lowest level's plane: {q:?}");
            assert_eq!(c.level, h.state().session.model.guid(level), "the instance on that level");
        } else {
            assert!(q[1].abs() < 1e-6, "on the face: {q:?}");
        }
        shown.push((q, c.level));
        click_at(&mut h, at);
    }
    let m = &h.state().session.model;
    let placed: Vec<_> = m.elements.values().filter_map(|e| if let Element::Component(c) = e { Some(c.clone()) } else { None }).collect();
    assert_eq!(placed.len(), 1, "the fourth click places it: {}", h.state().status.text);
    for ((n, f), (q, _)) in m.adaptive_points(&placed[0]).into_iter().zip(&shown) {
        assert!((0..3).all(|i| (f.origin[i] - q[i]).abs() < 1e-6), "point {n} placed at {:?}, shown at {q:?}", f.origin);
    }
    assert_eq!(Some(placed[0].level), shown.last().map(|(_, l)| *l), "on the level shown");
    // The next panel's first point over that one's third: on it, and no point on the ground drawn beside it.
    let third = m.adaptive_points(&placed[0])[2].1.origin;
    let pointer = h.state().screen3(third) + vec2(4., -3.);
    h.hover_at(pointer);
    h.run();
    let (q, n, _) = next_3d(&h).expect("the next point shown");
    assert_eq!((q, n), (third, 1), "on the other's point");
    assert!(!diamond_near(&h, pointer), "no point on the face drawn beside it");
    // Off it, on the ground: the point a drawing tool takes there.
    let ground = h.state().screen3([1000., -2000., 0.]);
    h.hover_at(ground);
    h.run();
    assert!(diamond_near(&h, ground), "the point on the ground drawn");
}

#[test]
fn in_3d_a_one_point_family_stands_whole_at_the_pointer_before_its_click() {
    let mut h = super::adaptive_modelling::placing_a_post("");
    let mass = json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "height": 9000});
    h.state_mut().session.execute("mass", &mass).unwrap();
    press(&mut h, "Default 3D View");
    facing_south(&mut h);
    h.state_mut().set_tool(Tool::Component);
    h.run();
    let p = [3000., -3000., 0.];
    let at = h.state().screen3(p);
    h.hover_at(at);
    h.run();
    let (q, n, c) = next_3d(&h).expect("its point shown");
    assert_eq!((n, c.family.as_str()), (1, "Post"), "the post shown whole before its click");
    assert!((0..2).all(|i| (q[i] - p[i]).abs() < 60.) && q[2].abs() < 1e-9, "{q:?}");
    assert!(h.state().place_preview.painted.get() > 0, "see-through");
    let reach = h.state().place_preview.reach.get().expect("drawn");
    for corner in [[q[0] - 200., q[1] - 200., 0.], [q[0] + 200., q[1] + 200., 1000.]] {
        let s = h.state().screen3(corner);
        assert!(reach.expand(2.0).contains(s), "the post drawn, {reach:?}, reaches its corner {corner:?} at {s:?}");
    }
    click_at(&mut h, at);
    let m = &h.state().session.model;
    let placed: Vec<_> = m.elements.values().filter_map(|e| if let Element::Component(c) = e { Some(c.clone()) } else { None }).collect();
    assert_eq!(placed.len(), 1, "its one click places it: {}", h.state().status.text);
    let point = m.adaptive_points(&placed[0])[0].1.origin;
    assert!((0..3).all(|i| (point[i] - q[i]).abs() < 1e-6), "placed at {point:?}, shown at {q:?}");
}

#[test]
fn in_hidden_line_a_panels_points_go_on_the_nodes_a_twisted_faces_strips_stand_in_front_of() {
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    let s = &mut h.state_mut().session;
    // Its top turned an eighth of a turn clockwise: the 3D view draws its sides in flat strips, which stand up to 86 mm in front
    // of the nodes on its south face, and Hidden Line draws them opaque.
    let top = json!([[-536, 2707], [3707, -1536], [6536, 1293], [2293, 5536]]);
    let made = s.execute("mass", &json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "top": top, "height": 9000}));
    let mass = made.unwrap()["id"].as_u64().unwrap();
    s.execute("family", &json!({"name": "Panel", "types": {"A": {}}, "adaptive": bimcraft_core::adaptive::four_point_panel()})).unwrap();
    let made = s.execute("divide_surface", &json!({"mass": mass, "faces": [0], "u": {"number": 10}, "v": {"number": 10}, "nodes": true}));
    let surface = made.unwrap()["ids"][0].as_u64().unwrap();
    s.execute("visual_style", &json!({"style": "hidden_line"})).unwrap();
    h.run();
    press(&mut h, "Default 3D View");
    // Looking north at the face, near enough that at those nodes' pixels the picture shows the strips, not the grid's lines.
    let c = h.state().orbit.camera.unwrap();
    h.state_mut().orbit.camera = Some(bimcraft_core::view3d::Camera {
        azimuth: -90.,
        elevation: 0.,
        target: [3000., 0., 4500.],
        scale: f64::from(c.height) / 11_000.,
        lens: None,
        ..c
    });
    h.state_mut().component = Some(("Panel".into(), "A".into()));
    h.state_mut().set_tool(Tool::Component);
    h.run();
    let g = grid(&h, surface);
    // Four nodes whose strip stands 71 to 86 mm in front of them: each click is on the node, not on the strip.
    let nodes = [(4, 4), (6, 6), (5, 9), (4, 9)];
    for (k, (u, v)) in nodes.iter().enumerate() {
        let at = h.state().screen3(g.point(*u, *v).unwrap());
        click_at(&mut h, at);
        if k < 3 {
            assert_eq!(h.state().adaptive_hosts.len(), k + 1, "point {} on its node: {}", k + 1, h.state().status.text);
        }
    }
    let placed = panels(&h);
    assert_eq!(placed.len(), 1, "the fourth click places it: {}", h.state().status.text);
    let m = &h.state().session.model;
    let Some(Element::Component(c)) = m.elements.get(placed[0]) else { panic!("a component") };
    let guid = m.guid(surface);
    for (n, (u, v)) in (1..).zip(nodes) {
        assert_eq!(c.adaptive.as_ref().unwrap().hosts.get(&n), Some(&PointHost::Node { surface: guid, u, v }), "point {n}");
    }
}

#[test]
fn repeat_fills_the_grid_with_copies_of_the_panel_selected() {
    let (mut h, mass) = tower();
    let surface = south(&mut h, mass);
    let node = |u: u32, v: u32| json!({"on": "node", "surface": surface, "u": u, "v": v});
    let hosts = json!({"1": node(0, 0), "2": node(1, 0), "3": node(1, 1), "4": node(0, 1)});
    let made = h.state_mut().session.execute("adaptive_place", &json!({"family": "Panel", "placements": [{"adaptive": {"hosts": hosts}}]}));
    let panel = made.unwrap()["ids"][0].as_u64().unwrap();
    h.state_mut().selection = vec![panel];
    h.run();
    topmost(&mut h, "Modify");
    press(&mut h, "Repeat");
    assert_eq!(panels(&h).len(), 6 * 9, "one on every cell: {}", h.state().status.text);
    assert!(h.state().status.text.contains("53"), "{}", h.state().status.text);
    assert_eq!(h.state().session.history().last().copied(), Some("Repeat"));
}

#[test]
fn a_selection_box_in_3d_lights_and_takes_a_divided_surface_its_mass_and_a_panel() {
    let (mut h, mass) = tower();
    let surface = south(&mut h, mass);
    let hosts: serde_json::Map<String, serde_json::Value> = [(1, 1, 1), (2, 2, 1), (3, 2, 2), (4, 1, 2)]
        .into_iter()
        .map(|(n, u, v): (u32, u32, u32)| (n.to_string(), json!({"on": "node", "surface": surface, "u": u, "v": v})))
        .collect();
    let panel = h
        .state_mut()
        .session
        .execute("adaptive_place", &json!({"family": "Panel", "placements": [{"adaptive": {"hosts": hosts}}]}))
        .unwrap()["ids"][0]
        .as_u64()
        .unwrap();
    press(&mut h, "Default 3D View");
    h.run_steps(4);
    let on = |h: &Harness<BimApp>, p: [f64; 3]| h.state().screen3(p);
    // A crossing over a grid line away from the panel: the surface, and the mass behind it.
    let line = on(&h, [4000.0, 0.0, 6500.0]);
    let taken = box_in_3d(&mut h, line + vec2(8.0, -3.0), line - vec2(8.0, -3.0), "line");
    assert!(taken.contains(&surface) && taken.contains(&mass) && !taken.contains(&panel), "{taken:?}");
    // In the middle of an empty cell there is no line: the mass alone.
    let cell = on(&h, [4500.0, 0.0, 6500.0]);
    let taken = box_in_3d(&mut h, cell + vec2(3.0, -3.0), cell - vec2(3.0, -3.0), "cell");
    assert_eq!(taken, [mass]);
    // Over the panel's corner: all three.
    let corner = on(&h, [2000.0, 0.0, 2000.0]);
    let taken = box_in_3d(&mut h, corner + vec2(12.0, -12.0), corner - vec2(12.0, -12.0), "panel");
    assert!([surface, mass, panel].iter().all(|id| taken.contains(id)), "{taken:?}");
    // A window round the divided face takes the surface and the panel on it, and not the mass, which reaches past it.
    let at: Vec<Pos2> = [[0.0, 0.0, 0.0], [6000.0, 0.0, 0.0], [0.0, 0.0, 9000.0], [6000.0, 0.0, 9000.0]].map(|p| on(&h, p)).to_vec();
    let (lo, hi) = at.iter().fold((at[0], at[0]), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let taken = box_in_3d(&mut h, lo - vec2(6.0, 6.0), hi + vec2(6.0, 6.0), "window");
    assert!(taken.contains(&surface) && taken.contains(&panel) && !taken.contains(&mass), "{taken:?}");
}

/// A selection box dragged in the 3D view from `a` to `b`: what it takes, which is what it lit before it was let go.
fn box_in_3d(h: &mut Harness<BimApp>, a: Pos2, b: Pos2, name: &str) -> Vec<Id> {
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.state_mut().selection.clear();
    h.hover_at(a);
    h.run();
    h.event(button(a, true));
    h.run();
    for t in [0.5, 1.0] {
        h.hover_at(a + (b - a) * t);
        h.run();
    }
    h.run_steps(3);
    let mut lit = h.state().orbit.boxed.clone();
    if let Ok(folder) = std::env::var("BIMCRAFT_BOX_PREVIEW_DUMP") {
        h.render().unwrap().save(std::path::Path::new(&folder).join(format!("divided-{name}.png"))).unwrap();
    }
    h.event(button(b, false));
    h.run();
    let mut taken = h.state().selection.clone();
    lit.sort_unstable();
    taken.sort_unstable();
    assert_eq!(lit, taken, "{name}: what is lit is what is taken");
    taken
}

/// The 3D view looking north at the south face, the whole tower in view.
fn facing_the_south_face(h: &mut Harness<BimApp>) {
    press(h, "Default 3D View");
    let c = h.state().orbit.camera.unwrap();
    h.state_mut().orbit.camera = Some(bimcraft_core::view3d::Camera {
        azimuth: -90.,
        elevation: 0.,
        target: [3000., 0., 4500.],
        scale: f64::from(c.height) / 11_000.,
        lens: None,
        ..c
    });
    h.run();
    h.run();
}

#[test]
fn in_3d_a_grid_line_near_the_pointer_is_lit_and_taken_and_tab_over_a_cell_offers_its_surface() {
    let (mut h, mass) = tower();
    let surface = south(&mut h, mass);
    facing_the_south_face(&mut h);
    let hover = crate::orbit::rgb(crate::style::canvas_pal().hover);
    // Three points beside the u line 4 m along, halfway up a cell: the picture shows the mass there.
    let beside = h.state().screen3([4000.0, 0.0, 6500.0]) + vec2(3.0, 0.0);
    h.hover_at(beside);
    h.run();
    h.run();
    let tints = h.state().orbit.tints_shown();
    assert!(tints.contains(&(surface, hover)), "the surface lit under the pointer: {tints:?}");
    assert!(!tints.iter().any(|(id, _)| *id == mass), "not its mass: {tints:?}");
    click_at(&mut h, beside);
    assert_eq!(h.state().selection, [surface], "a click beside its line takes the surface");
    // In the middle of a cell no line is near: the mass, and Tab offers the surface on it.
    let cell = h.state().screen3([4500.0, 0.0, 6500.0]);
    click_at(&mut h, cell);
    assert_eq!(h.state().selection, [mass], "the middle of a cell takes the mass");
    h.hover_at(cell);
    h.run();
    h.run();
    key(&mut h, Key::Tab);
    assert_eq!(h.state().nested_tab.current(), Some(surface), "Tab over a cell steps to the divided surface");
    click_at(&mut h, cell);
    assert_eq!(h.state().selection, [surface], "Tab and a click take it");
}

#[test]
fn paint_beside_a_grid_line_paints_the_wall_flush_on_the_face() {
    let (mut h, mass) = tower();
    let surface = south(&mut h, mass);
    // A wall along the face, its outer face 20 mm in front of the grid, as a wall made by face stands.
    let s = &mut h.state_mut().session;
    s.execute("type", &json!({"category": "wall", "name": "Skin", "thickness": 200})).unwrap();
    let wall =
        s.execute("wall", &json!({"points": [[0, 80], [6000, 80]], "height": 9000, "type": "Skin"})).unwrap()["ids"][0].as_u64().unwrap();
    h.run();
    topmost(&mut h, "Modify");
    press(&mut h, "Paint");
    assert_eq!(h.state().tool, Tool::Paint);
    facing_the_south_face(&mut h);
    let hover = crate::orbit::rgb(crate::style::canvas_pal().hover);
    // Beside a grid line: a line has no face to paint, so Paint lights and paints the wall the pointer is over.
    let beside = h.state().screen3([4000.0, 0.0, 6500.0]) + vec2(3.0, 0.0);
    h.hover_at(beside);
    h.run();
    h.run();
    let tints = h.state().orbit.tints_shown();
    assert!(tints.contains(&(wall, hover)) && !tints.iter().any(|(id, _)| *id == surface), "{tints:?}");
    click_at(&mut h, beside);
    assert!(!h.state().status.error, "{}", h.state().status.text);
    assert!(field(&h, wall, "params").get("Paint").is_some(), "{}", field(&h, wall, "params"));
}

#[test]
fn in_a_section_a_grid_line_near_the_pointer_is_taken() {
    let (mut h, mass) = tower();
    let surface = south(&mut h, mass);
    let made = h.state_mut().session.execute("section", &json!({"start": [-1000, -3000], "end": [7000, -3000], "depth": 6000}));
    let view = made.unwrap()["id"].as_u64().unwrap();
    h.state_mut().open_sheet(Sheet::Section(view));
    h.run();
    h.run();
    let on = |h: &Harness<BimApp>, x: f64, z: f64| {
        let m = &h.state().session.model;
        let shown = h.state().canvas.view(view).unwrap();
        let (cam, _) = bimcraft_core::render::section_camera(m, view, shown).unwrap();
        let (x, y, _) = cam.project([x, 0.0, z]);
        h.state().canvas.rect.min + vec2(x as f32, y as f32)
    };
    let beside = on(&h, 4000.0, 6500.0) + vec2(3.0, 0.0);
    click_at(&mut h, beside);
    assert_eq!(h.state().selection, [surface], "a click beside its line takes the surface");
    // A section leaves the mass out: in the middle of a cell there is nothing to take.
    let cell = on(&h, 4500.0, 6500.0);
    click_at(&mut h, cell);
    assert!(h.state().selection.is_empty(), "{:?}", h.state().selection);
}

/// The tower with forty drums far behind it: more triangles than the view looks through whole for a pick near the pointer.
fn tower_among_drums() -> (Harness<'static, BimApp>, Id, Id) {
    let (mut h, mass) = tower();
    let drum = json!({"name": "Drum", "category": "generic", "types": {"T": {}},
        "forms": [{"sketch": [{"centre": [0, 0], "radius": 800}], "from": 0, "to": 2000}]});
    let s = &mut h.state_mut().session;
    s.execute("family", &drum).unwrap();
    for i in 0..40 {
        s.execute("component", &json!({"family": "Drum", "type": "T", "at": [i * 2000, 60_000]})).unwrap();
    }
    let surface = south(&mut h, mass);
    (h, mass, surface)
}

#[test]
fn a_pointer_moving_over_a_big_model_never_makes_the_window_wait_for_what_picks_look_through() {
    let (mut h, mass, surface) = tower_among_drums();
    facing_the_south_face(&mut h);
    let hover = crate::orbit::rgb(crate::style::canvas_pal().hover);
    // As after an edit: the scene is in the view, and the thread beside it has not made what picks look through yet.
    let model = Arc::clone(&h.state().session.model);
    let scene = Arc::new(bimcraft_core::view3d::Scene::new(&model));
    assert!(!scene.picks_ready(), "a scene big enough to need it, just made");
    h.state_mut().orbit.scene = Some((model, Arc::clone(&scene)));
    // It asks for another frame until that is made: frames are counted here, not run until it is still.
    h.run_steps(3);
    let line = h.state().screen3([4000.0, 0.0, 6500.0]);
    let move_to = |h: &mut Harness<BimApp>, dx: f32| {
        h.hover_at(line + vec2(dx, 0.0));
        h.run_steps(3);
    };
    move_to(&mut h, 3.0);
    assert!(!scene.picks_ready(), "the pointer beside a line");
    let tints = h.state().orbit.tints_shown();
    assert!(tints.contains(&(mass, hover)), "what the pixel shows is lit meanwhile: {tints:?}");
    h.key_press(Key::Tab);
    h.run_steps(3);
    assert!(!scene.picks_ready(), "Tab");
    for tool in [Tool::Measure(None), Tool::Dimension(DimMode::Aligned, Vec::new()), Tool::SpecifyPoint, Tool::Move(None)] {
        h.state_mut().selection = vec![mass];
        h.state_mut().set_tool(tool.clone());
        move_to(&mut h, 4.0);
        move_to(&mut h, 3.0);
        assert!(!scene.picks_ready(), "the pointer with {tool:?}");
    }
    h.state_mut().set_tool(Tool::Modify);
    h.state_mut().selection.clear();
    // Once it is made, the line near the pointer is lit without the pointer moving again.
    move_to(&mut h, 3.0);
    scene.ready_for_picks();
    h.run();
    h.run();
    let tints = h.state().orbit.tints_shown();
    assert!(tints.contains(&(surface, hover)), "{tints:?}");
}

#[test]
fn a_scene_refined_for_the_camera_comes_ready_for_picks() {
    let (mut h, ..) = tower_among_drums();
    press(&mut h, "Default 3D View");
    h.state_mut().orbit.refines = true;
    let c = h.state().orbit.camera.unwrap();
    h.state_mut().orbit.camera =
        Some(bimcraft_core::view3d::Camera { azimuth: 90., elevation: 0., target: [40_000., 60_000., 1000.], scale: 0.5, lens: None, ..c });
    let scene = |h: &Harness<BimApp>| h.state().orbit.scene.as_ref().map(|(_, s)| Arc::clone(s)).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while scene(&h).refined_count() == 0 {
        assert!(std::time::Instant::now() < deadline, "the scene refined");
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    // The frame that shows it, before the pointer comes near anything.
    assert!(scene(&h).picks_ready(), "made by the worker that refined it");
}
