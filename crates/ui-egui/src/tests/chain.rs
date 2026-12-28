//! Tab's tangent chain (ТЗ-052): a line's chain of lines meeting it at shared ends, lit whole, taken by a click or Enter,
//! and kept to its own category. The chain builder itself is the core's (`bimcraft_core::chain`).

use super::*;
use crate::editor::select_box::Picked;
use bimcraft_core::family::views::Which;

/// Four detail lines making a rectangle, separate elements as the Line tool makes them.
fn detailed() -> Harness<'static, BimApp> {
    let mut h = app(BOX);
    for (a, b) in [
        ([1000.0, 1000.0], [5000.0, 1000.0]),
        ([5000.0, 1000.0], [5000.0, 4000.0]),
        ([5000.0, 4000.0], [1000.0, 4000.0]),
        ([1000.0, 4000.0], [1000.0, 1000.0]),
    ] {
        h.state_mut().run("detail_line", json!({"view": "Level 1", "start": a, "end": b})).expect("a detail line");
    }
    h.run();
    h
}

#[test]
fn tab_highlights_the_whole_detail_line_chain() {
    let mut h = detailed();
    hover(&mut h, P2(3000.0, 1000.0));
    assert!(h.state().canvas.chain_members().is_empty(), "nothing is lit before Tab");
    key(&mut h, Key::Tab);
    assert_eq!(h.state().canvas.chain_members().len(), 4, "the whole rectangle is one chain");
    assert!(h.state().selection.is_empty(), "lighting is not selecting");
    assert!(h.state().status.text.contains("Chain: 4 lines"), "{}", h.state().status.text);
}

#[test]
fn click_on_a_highlighted_chain_selects_every_line() {
    let mut h = detailed();
    hover(&mut h, P2(3000.0, 1000.0));
    key(&mut h, Key::Tab);
    click(&mut h, P2(3000.0, 1000.0));
    let mut want = ids(&h, "line");
    let mut got = h.state().selection.clone();
    want.sort_unstable();
    got.sort_unstable();
    assert_eq!(got, want, "all four lines are selected");
    assert!(h.state().canvas.chain_members().is_empty(), "the chain goes after the click");
}

#[test]
fn escape_clears_the_chain_without_changing_the_selection() {
    let mut h = detailed();
    hover(&mut h, P2(3000.0, 1000.0));
    key(&mut h, Key::Tab);
    assert_eq!(h.state().canvas.chain_members().len(), 4);
    key(&mut h, Key::Escape);
    assert!(h.state().canvas.chain_members().is_empty());
    assert!(h.state().selection.is_empty(), "nothing was selected by Escape");
}

#[test]
fn moving_the_pointer_away_resets_the_chain() {
    let mut h = detailed();
    hover(&mut h, P2(3000.0, 1000.0));
    key(&mut h, Key::Tab);
    assert_eq!(h.state().canvas.chain_members().len(), 4);
    hover(&mut h, P2(7000.0, 7000.0));
    assert!(h.state().canvas.chain_members().is_empty(), "the pointer left the chain");
    assert!(h.state().selection.is_empty());
}

#[test]
fn tab_cycles_a_chain_and_the_elements_under_it() {
    let mut h = app(BOX);
    h.state_mut().run("detail_line", json!({"view": "Level 1", "start": [1000, 0], "end": [7000, 0]})).expect("a line");
    h.run();
    let lines = ids(&h, "line");
    let walls = ids(&h, "wall");
    hover(&mut h, P2(3000.0, 0.0));
    key(&mut h, Key::Tab);
    let members: Vec<Id> = h.state().canvas.chain_candidates.iter().flat_map(|c| c.members()).collect();
    assert!(members.iter().any(|id| lines.contains(id)), "the detail line is a candidate");
    assert!(members.iter().any(|id| walls.contains(id)), "the wall beneath it is a candidate too");
}

#[test]
fn enter_selects_the_highlighted_candidate() {
    let mut h = app(BOX);
    h.state_mut().run("detail_line", json!({"view": "Level 1", "start": [1000, 1000], "end": [3000, 1000]})).expect("a line");
    h.run();
    let line = ids(&h, "line")[0];
    hover(&mut h, P2(2000.0, 1000.0));
    key(&mut h, Key::Tab);
    key(&mut h, Key::Enter);
    assert_eq!(h.state().selection, vec![line], "Enter takes what Tab lit");
}

#[test]
fn tab_on_a_single_line_still_works() {
    let mut h = app(BOX);
    h.state_mut().run("detail_line", json!({"view": "Level 1", "start": [1000, 1000], "end": [3000, 1000]})).expect("a line");
    h.run();
    hover(&mut h, P2(2000.0, 1000.0));
    key(&mut h, Key::Tab);
    assert_eq!(h.state().canvas.chain_members().len(), 1, "one line is its own chain");
    assert!(h.state().selection.is_empty());
}

#[test]
fn chain_of_walls_at_corners_selects_the_wall_run() {
    let mut h = app(BOX);
    hover(&mut h, P2(4000.0, 0.0));
    key(&mut h, Key::Tab);
    assert_eq!(h.state().canvas.chain_members().len(), 4, "four walls round a corner each way");
    click(&mut h, P2(4000.0, 0.0));
    assert_eq!(h.state().selection.len(), 4);
}

#[test]
fn ctrl_click_adds_and_shift_click_removes_the_chain() {
    let mut h = detailed();
    h.state_mut().run("detail_line", json!({"view": "Level 1", "start": [1000, 5000], "end": [3000, 5000]})).expect("a line");
    h.run();
    let extra = *ids(&h, "line").last().expect("the extra line");
    click(&mut h, P2(2000.0, 5000.0));
    assert_eq!(h.state().selection, vec![extra]);
    hover(&mut h, P2(3000.0, 1000.0));
    key(&mut h, Key::Tab);
    click_with(&mut h, P2(3000.0, 1000.0), Modifiers::COMMAND);
    assert_eq!(h.state().selection.len(), 5, "the chain joins the extra line");
    hover(&mut h, P2(3000.0, 1000.0));
    key(&mut h, Key::Tab);
    click_with(&mut h, P2(3000.0, 1000.0), Modifiers::SHIFT);
    assert_eq!(h.state().selection, vec![extra], "the chain is taken away");
}

#[test]
fn a_hidden_line_is_not_in_the_chain() {
    let mut h = detailed();
    let lines = ids(&h, "line");
    h.state_mut().run("graphics", json!({"view": "Level 1", "hide_elements": [lines[1]]})).expect("hidden");
    h.run();
    hover(&mut h, P2(3000.0, 1000.0));
    key(&mut h, Key::Tab);
    let members = h.state().canvas.chain_members();
    assert!(!members.contains(&lines[1]), "the hidden line is out: {members:?}");
}

#[test]
fn a_right_click_takes_the_highlighted_chain() {
    let mut h = detailed();
    hover(&mut h, P2(3000.0, 1000.0));
    key(&mut h, Key::Tab);
    let at = h.state().screen(P2(3000.0, 1000.0));
    right_click_at(&mut h, at);
    assert_eq!(h.state().selection.len(), 4, "the chain is selected before the menu");
}

#[test]
fn tab_in_3d_chains_the_walls() {
    let mut h = app(BOX);
    shortcut(&mut h, "3D");
    assert_eq!(h.state().sheet, Sheet::View3D);
    // The default view fits the model on its first frame; on a slower run the camera and the scene settle a frame or so
    // later, so wait for the walls to be in the scene and in view before pointing at one.
    for _ in 0..8 {
        let ready = h.state().orbit.camera.is_some()
            && h.state().orbit.rect.width() > 1.0
            && h.state().orbit.scene.as_ref().is_some_and(|(_, scene)| scene.ids().count() > 0);
        if ready {
            break;
        }
        h.run();
    }
    // The south wall's axis, at a few places along it: whichever the picture puts under the pointer, the whole wall run
    // is what Tab lights.
    let mut members = Vec::new();
    for x in [4000.0, 2000.0, 6000.0] {
        let at = h.state().screen3([x, 0.0, 1500.0]);
        h.hover_at(at);
        h.run();
        key(&mut h, Key::Tab);
        members = h.state().canvas.chain_members();
        if members.len() >= 2 {
            break;
        }
    }
    let walls = ids(&h, "wall");
    assert!(members.len() >= 2, "the wall's chain in 3D: {members:?}");
    assert!(members.iter().all(|id| walls.contains(id)), "walls only: {members:?}");
}

#[test]
fn tab_does_not_join_a_grid_to_a_detail_line_on_it() {
    let mut h = app(&format!("{BOX}\ngrid {{\"start\": [0, 2000], \"end\": [8000, 2000]}}"));
    h.state_mut().run("detail_line", json!({"view": "Level 1", "start": [2000, 2000], "end": [6000, 2000]})).expect("a line");
    h.run();
    let before = ids(&h, "line");
    hover(&mut h, P2(4000.0, 2000.0));
    key(&mut h, Key::Tab);
    let members = h.state().canvas.chain_members();
    assert!(members.iter().all(|id| before.contains(id) || ids(&h, "grid").contains(id)), "{members:?}");
    assert!(!members.iter().any(|id| before.contains(id)) || !members.iter().any(|id| ids(&h, "grid").contains(id)));
}

#[test]
fn tab_in_a_sketch_picks_the_whole_contour() {
    let mut h = app(&format!("{BOX}\nfloor {{}}"));
    let f = ids(&h, "floor")[0];
    h.state_mut().selection = vec![f];
    h.run();
    press(&mut h, "Modify | Floors");
    press(&mut h, "Edit Boundary");
    key(&mut h, Key::Escape);
    assert_eq!(h.state().tool, Tool::Modify);
    hover(&mut h, P2(4000.0, 6000.0));
    key(&mut h, Key::Tab);
    let sk = h.state().sketch.as_ref().expect("a sketch");
    assert_eq!(sk.chain_members().len(), 4, "the floor's outline is one closed chain");
    assert!(sk.picked.is_empty(), "Tab does not pick before a click");
    click(&mut h, P2(4000.0, 6000.0));
    let sk = h.state().sketch.as_ref().expect("a sketch");
    assert_eq!(sk.picked.len(), 4, "the click takes the chain");
    assert!(sk.chain_members().is_empty());
}

#[test]
fn a_tab_the_input_hook_took_still_chains_in_a_section() {
    let mut h = app(&format!("{BOX}\nsection {{\"start\": [-1000, 3000], \"end\": [9000, 3000]}}"));
    for (a, b) in [([2000.0, 1500.0], [4000.0, 1500.0]), ([4000.0, 1500.0], [6000.0, 1500.0])] {
        h.state_mut().run("detail_line", json!({"view": "Section 1", "start": a, "end": b})).expect("a detail line");
    }
    browse(&mut h, "Section 1");
    hover(&mut h, P2(3000.0, 1500.0));
    // In the app the key is not in the frame's events, only the flag is.
    h.state_mut().tab_cycle = true;
    h.run();
    assert!(!h.state().canvas.chain_members().is_empty(), "the section took the hooked Tab");
}

const TRIANGLE: &str = r#"family {"name": "Triangle", "category": "generic", "types": {"T": {}}, "ref_lines": [{"guid": "f2000000-0000-4000-8000-000000000001", "start": [-1000, -1000, 0], "end": [1000, -1000, 0]}, {"guid": "f2000000-0000-4000-8000-000000000002", "start": [1000, -1000, 0], "end": [0, 1000, 0]}, {"guid": "f2000000-0000-4000-8000-000000000003", "start": [0, 1000, 0], "end": [-1000, -1000, 0]}]}"#;

#[test]
fn tab_in_a_family_selects_reference_lines_as_one_set() {
    use super::family_views::{editor, open, view};
    let (mut h, _) = open(TRIANGLE, "Triangle");
    view(&mut h, Some(Which::Plan));
    let at = editor(&h).views.screen_of([0.0, -1000.0, 0.0]).expect("the plan");
    h.hover_at(at);
    h.run();
    key(&mut h, Key::Tab);
    assert_eq!(editor(&h).views.chain_members().len(), 3, "the triangle is one chain");
    assert!(editor(&h).selection.is_empty(), "Tab does not select");
    click_at(&mut h, at);
    let picked: Vec<Picked> = editor(&h).selection.items().to_vec();
    assert_eq!(picked.len(), 3, "the click takes all three reference lines: {picked:?}");
    assert!(picked.iter().all(|p| matches!(p, Picked::Line(_))));
}

/// Model lines and symbolic lines chain too, each with its own kind: here a model line, a symbolic line and a reference line all
/// end at one corner. The arc goes on where the symbolic line stops.
#[test]
fn tab_in_a_family_chains_model_lines_and_symbolic_lines_each_with_their_own() {
    use super::family_views::{editor, open, view};
    const LINES: &str = r#"family {"name": "Lines", "category": "generic", "types": {"T": {}}, "ref_planes": [{"guid": "f3000000-0000-4000-8000-000000000005", "name": "Upper", "start": [-2000, 0, 300], "end": [2000, 0, 300], "up": [0, 1, 0]}], "ref_lines": [{"guid": "f3000000-0000-4000-8000-000000000001", "start": [1000, -1000, 0], "end": [1000, -1400, 0]}], "model_lines": [{"guid": "f3000000-0000-4000-8000-000000000002", "start": [-1000, -1000, 0], "end": [1000, -1000, 0]}, {"guid": "f3000000-0000-4000-8000-000000000003", "start": [-1000, -1000, 0], "end": [-1000, 600, 0]}, {"guid": "f3000000-0000-4000-8000-000000000004", "start": [-1000, 600, 300], "end": [-400, 600, 300], "host": {"plane": "f3000000-0000-4000-8000-000000000005"}}], "symbols": [{"line": [[1000, -1000], [1000, 300]]}, {"arc": {"centre": [700, 300], "radius": 300, "from": 0, "to": 90}}, {"line": [[-300, 300], [-300, 900]]}]}"#;
    let (mut h, _) = open(LINES, "Lines");
    view(&mut h, Some(Which::Plan));
    let mut take = |p: [f64; 3]| {
        let at = editor(&h).views.screen_of(p).expect("the plan");
        h.hover_at(at);
        h.run();
        key(&mut h, Key::Tab);
        let lit = editor(&h).views.chain_members().len();
        click_at(&mut h, at);
        let mut picked: Vec<Picked> = editor(&h).selection.items().to_vec();
        picked.sort();
        (lit, picked)
    };
    let (lit, picked) = take([500.0, -1000.0, 0.0]);
    assert_eq!(lit, 2, "the third model line meets them in plan alone, 300 above");
    assert!(picked.len() == 2 && picked.iter().all(|p| matches!(p, Picked::ModelLine(_))), "{picked:?}");
    let on_arc = 300.0 * std::f64::consts::FRAC_1_SQRT_2;
    let (lit, picked) = take([700.0 + on_arc, 300.0 + on_arc, 0.0]);
    assert_eq!((lit, picked), (2, vec![Picked::Symbol(0), Picked::Symbol(1)]));
}

/// With another plan beside it, drawn before it or after it, the plan whose sketch is edited keeps Tab and its chain: the
/// sketch is both plans', the pointer only the active one's.
#[test]
fn tab_in_a_sketch_steps_with_another_plan_beside_it() {
    for other_first in [false, true] {
        let mut h = app(&format!("{BOX}\nfloor {{\"offset\": 200}}"));
        let floor = ids(&h, "floor")[0];
        let levels: Vec<Id> = h.state().session.model.levels().iter().map(|(id, _)| *id).collect();
        h.state_mut().open_sheet(Sheet::Plan(levels[1]));
        h.state_mut().open_sheet(Sheet::Plan(levels[0]));
        h.state_mut().views = if other_first { [levels[1], levels[0]] } else { [levels[0], levels[1]] }.map(Sheet::Plan).to_vec();
        h.run();
        press(&mut h, "View");
        from_list(&mut h, "Windows", "Tile Views");
        h.state_mut().selection = vec![floor];
        h.run();
        press(&mut h, "Modify | Floors");
        press(&mut h, "Edit Boundary");
        h.run_steps(4);
        key(&mut h, Key::Escape);
        let south =
            h.state().sketch.as_ref().expect("a sketch").lines.iter().map(|l| l.middle()).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        hover(&mut h, south);
        let lit = |h: &Harness<BimApp>| h.state().sketch.as_ref().map_or(0, |s| s.chain_length());
        key(&mut h, Key::Tab);
        h.run_steps(3);
        assert_eq!(lit(&h), 4, "other first: {other_first}: the boundary stays lit");
        key(&mut h, Key::Tab);
        h.run_steps(3);
        assert_eq!(lit(&h), 1, "other first: {other_first}: the next Tab steps to the line alone");
    }
}

/// A slab under four joined lines on its outline, of `kind`.
fn slab_under(kind: &str) -> String {
    let at = [[-1000, -800], [1000, -800], [1000, 600], [-1000, 600]];
    let lines: Vec<_> =
        (0..4).map(|i| json!({"start": [at[i][0], at[i][1], 0], "end": [at[(i + 1) % 4][0], at[(i + 1) % 4][1], 0]})).collect();
    format!(
        "family {}",
        json!({"name": "Slab", "category": "generic", "types": {"T": {}}, "forms": [{"profile": at, "to": 300}], kind: lines})
    )
}

/// After the chain and the line, Tab goes on to what else lies under the pointer, and round again; Shift+Tab goes back.
#[test]
fn tab_in_a_familys_plan_goes_on_from_the_chain_to_the_form_under_it() {
    use super::family_views::{editor, open, view};
    for kind in ["model_lines", "ref_lines"] {
        let (mut h, _) = open(&slab_under(kind), "Slab");
        view(&mut h, Some(Which::Plan));
        let at = editor(&h).views.screen_of([400.0, -800.0, 0.0]).expect("the plan");
        h.hover_at(at);
        h.run();
        let lit = |h: &Harness<BimApp>| match editor(h).views.chain_members() {
            chain if chain.is_empty() => editor(h).lit().into_iter().collect(),
            chain => chain,
        };
        key(&mut h, Key::Tab);
        assert_eq!(lit(&h).len(), 4, "{kind}: the chain");
        key(&mut h, Key::Tab);
        let line = lit(&h);
        assert!(matches!(line.as_slice(), [Picked::ModelLine(_) | Picked::Line(_)]), "{kind}: the line alone: {line:?}");
        key(&mut h, Key::Tab);
        assert_eq!(lit(&h), [Picked::Form(0)], "{kind}: the slab under them");
        shift_key(&mut h, Key::Tab);
        assert_eq!(lit(&h), line, "{kind}: back to the line");
        key(&mut h, Key::Tab);
        assert_eq!(lit(&h), [Picked::Form(0)], "{kind}");
        key(&mut h, Key::Tab);
        assert_eq!(lit(&h).len(), 4, "{kind}: round to the chain");
        shift_key(&mut h, Key::Tab);
        assert_eq!(lit(&h), [Picked::Form(0)], "{kind}: and back round");
        click_at(&mut h, at);
        assert_eq!(editor(&h).selection.items(), [Picked::Form(0)], "{kind}: a click takes the slab");
    }
}

/// So in {3D}, over reference lines.
#[test]
fn tab_in_a_familys_3d_view_goes_on_from_the_chain_to_the_form_under_it() {
    use super::family_views::{editor, open, view};
    let (mut h, _) = open(&slab_under("ref_lines"), "Slab");
    view(&mut h, None);
    let at = editor(&h).drawn_3d().expect("{3D} drawn").screen(h.state().view_rect, [400.0, -800.0, 0.0]) - vec2(0.0, 3.0);
    h.hover_at(at);
    h.run();
    h.run();
    key(&mut h, Key::Tab);
    assert_eq!(editor(&h).views.chain_members().len(), 4, "the chain");
    key(&mut h, Key::Tab);
    assert_eq!(editor(&h).views.chain_members().len(), 1, "the line alone");
    key(&mut h, Key::Tab);
    assert!(editor(&h).views.chain_members().is_empty());
    assert_eq!(editor(&h).lit(), Some(Picked::Form(0)), "the slab: {:?}", editor(&h).views.stack);
    click_at(&mut h, at);
    assert_eq!(editor(&h).selection.items(), [Picked::Form(0)], "a click takes the slab");
}
