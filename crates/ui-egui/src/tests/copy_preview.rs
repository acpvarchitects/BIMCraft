//! What is copied is shown where it will stand while it is dragged, or before Copy's second click: in a plan and a section by its
//! outline, in the 3D view by its shadow, in the adaptive modeller by the family with the copies in it. Nothing is made until then, so
//! the pointer snaps to what was there when the drag began.
use super::project_copy_drag::{escape, let_go, press_to};
use super::*;
use crate::adaptive_view::Draw;

const CTRL: Modifiers = Modifiers::COMMAND;

/// The boxes round each thing of colour `ink` painted last frame.
fn inked(h: &Harness<BimApp>, ink: egui::Color32) -> Vec<egui::Rect> {
    fn go(s: &egui::Shape, ink: egui::Color32, out: &mut Vec<egui::Rect>) {
        let is = |s: &egui::epaint::PathStroke| matches!(s.color, egui::epaint::ColorMode::Solid(c) if c == ink);
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| go(s, ink, out)),
            egui::Shape::Path(p) if is(&p.stroke) => out.push(egui::Rect::from_points(&p.points)),
            egui::Shape::Rect(r) if r.stroke.color == ink => out.push(r.rect),
            egui::Shape::LineSegment { points, stroke } if stroke.color == ink => out.push(egui::Rect::from_two_pos(points[0], points[1])),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|s| go(&s.shape, ink, &mut out));
    out
}

/// Whether something in the accent is painted round `at`, a few pixels wide of it, and no wider than `size`.
fn outlined(h: &Harness<BimApp>, at: Pos2, size: egui::Vec2) -> bool {
    let near = egui::Rect::from_center_size(at, size);
    inked(h, crate::style::pal().accent).iter().any(|r| r.width() > 2.0 && near.contains(r.min) && near.contains(r.max))
}

#[test]
fn a_plans_copy_drag_shows_the_outline_where_it_will_stand_and_the_original_stays_drawn() {
    let mut h = app("column {\"at\": [2000, 3000]}\ncolumn {\"at\": [6000, 3000]}");
    let (a, b) = (h.state().screen(P2(2000.0, 3000.0)), h.state().screen(P2(2000.0, 5500.0)));
    let model = Arc::clone(&h.state().session.model);
    assert!(!outlined(&h, b, vec2(60.0, 60.0)));
    press_to(&mut h, a, b, CTRL);
    assert!(outlined(&h, b, vec2(60.0, 60.0)), "its outline at the pointer");
    assert!(Arc::ptr_eq(&model, &h.state().session.model), "nothing is made yet");
    let_go(&mut h, b, CTRL);
    assert_eq!(ids(&h, "column").len(), 3);
}

#[test]
fn a_section_shows_the_box_of_what_is_copied_by_a_drag_and_by_the_tool() {
    let mut h = app(
        "column {\"at\": [1000, 0], \"height\": 2000}\nsection {\"name\": \"Side\", \"start\": [-1000, -3000], \"end\": [9000, -3000]}",
    );
    let section = ids(&h, "section")[0];
    h.state_mut().open_sheet(Sheet::Section(section));
    for _ in 0..4 {
        h.run();
    }
    let model = Arc::clone(&h.state().session.model);
    let at = |h: &Harness<BimApp>, x: f64| h.state().screen(P2(x, 1000.0));
    // Two metres high, near half a metre wide.
    let tall = (h.state().screen(P2(0.0, 0.0)).y - h.state().screen(P2(0.0, 2000.0)).y) * 1.2;
    let (a, b) = (at(&h, 2000.0), at(&h, 6000.0));
    assert!(!outlined(&h, b, vec2(tall / 2.0, tall)));
    press_to(&mut h, a, b, CTRL);
    assert!(outlined(&h, b, vec2(tall / 2.0, tall)), "{}", h.state().status.text);
    assert!(Arc::ptr_eq(&model, &h.state().session.model));
    escape(&mut h);
    let_go(&mut h, b, CTRL);
    h.state_mut().selection = ids(&h, "column");
    h.state_mut().set_tool(Tool::Copy(None));
    h.run();
    click_at(&mut h, a);
    h.hover_at(b);
    h.run();
    h.run();
    assert!(outlined(&h, b, vec2(tall / 2.0, tall)), "before the second click");
    assert_eq!(ids(&h, "column").len(), 1);
}

#[test]
fn the_3d_views_copy_drag_shows_the_shadow_of_what_is_copied() {
    let mut h = app("wall {\"points\": [[0,0],[8000,0]], \"height\": 3000}\nwall {\"points\": [[0,3000],[8000,3000]], \"height\": 3000}");
    press(&mut h, "Default 3D View");
    let on = |h: &Harness<BimApp>, y: f64| h.state().screen3([4000.0, y, 1500.0]);
    let shadow = egui::Color32::from_rgb(70, 120, 190);
    let model = Arc::clone(&h.state().session.model);
    let (a, b) = (on(&h, -100.0), on(&h, -3100.0));
    assert!(inked(&h, shadow).is_empty());
    press_to(&mut h, a, b, CTRL);
    let foot = h.state().screen3([0.0, -3000.0, 0.0]);
    let drawn = inked(&h, shadow);
    assert!(drawn.iter().any(|r| r.expand(40.0).contains(foot)), "{drawn:?} {foot:?}");
    assert!(Arc::ptr_eq(&model, &h.state().session.model));
    escape(&mut h);
    h.run();
    assert!(inked(&h, shadow).is_empty(), "given up, it goes");
    let_go(&mut h, b, CTRL);
}

/// Points of the adaptive family the view last showed with the copies in it.
fn ahead(h: &Harness<BimApp>) -> Option<(Vec<[f64; 3]>, usize)> {
    let (d, chosen) = h.state().active_family().unwrap().modeller.ahead.clone()?;
    let r = d.evaluate(&Default::default(), &d.preview);
    Some((d.nodes.iter().filter_map(|n| r.origin(&n.id)).collect(), chosen.len()))
}

#[test]
fn the_adaptive_modeller_shows_the_copies_before_they_are_made() {
    let mut h = super::adaptive_modelling::two_points();
    let nodes = |h: &Harness<BimApp>| h.state().active_family().unwrap().adaptive.as_ref().unwrap().nodes.len();
    let on = |h: &Harness<BimApp>, p: [f64; 3]| h.state().active_family().unwrap().modeller.screen(p);
    let (a, b) = (on(&h, [2000.0, 0.0, 0.0]), on(&h, [2000.0, -800.0, 0.0]));
    press_to(&mut h, a, b, CTRL);
    let (points, chosen) = ahead(&h).expect("the copy shown");
    assert!(points.len() == 3 && (points[2][1] + 800.0).abs() < 15.0 && chosen == 1, "{points:?}");
    assert_eq!(nodes(&h), 2, "the family hasn't it yet");
    // Ctrl let go: a move is shown.
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run();
    let (points, _) = ahead(&h).expect("the move shown");
    assert!(points.len() == 2 && (points[1][1] + 800.0).abs() < 15.0, "{points:?}");
    escape(&mut h);
    assert!(ahead(&h).is_none());
    let_go(&mut h, b, CTRL);
    // Copy's second point the same.
    let first = h.state().active_family().unwrap().adaptive.as_ref().unwrap().nodes[0].id.clone();
    {
        let m = &mut h.state_mut().active_family_mut().unwrap().modeller;
        (m.selection, m.tool) = (vec![first], Draw::Move { from: None, copy: true });
    }
    click_at(&mut h, a);
    h.hover_at(b);
    h.run();
    h.run();
    assert_eq!((ahead(&h).map(|(p, _)| p.len()), nodes(&h)), (Some(3), 2));
}
