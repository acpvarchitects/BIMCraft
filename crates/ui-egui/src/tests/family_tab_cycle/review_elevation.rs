use super::*;
use crate::tests::family_box_select::{near_segment, painted_lines};
use crate::tests::family_drag_move::family;
use bimcraft_core::family::Expr;

#[test]
fn a_stationary_click_selects_the_only_unpinned_candidate_behind_the_front_face() {
    let script = OVERLAP.replace(r#""to": 300"#, r#""to": 300, "pinned": true"#);
    let (mut h, _) = open(&script, "Overlap");
    view(&mut h, Some(Which::Elevation(Side::Front)));
    let probe = [700.0, 0.0, 150.0];
    hover_family(&mut h, probe);
    assert_eq!(editor(&h).views.stack, [Picked::Form(1), Picked::Form(0)]);
    h.state_mut().select_pinned = false;
    h.run();
    assert_eq!(editor(&h).views.stack, [Picked::Form(0)]);
    assert_eq!(editor(&h).lit(), Some(Picked::Form(0)));
    let at = editor(&h).views.screen_of(probe).unwrap();
    click_at(&mut h, at);
    assert_eq!(selected(&h), [Picked::Form(0)], "the plain click selects the same unpinned form the hover named");
}

#[test]
fn a_selection_box_released_at_its_start_clicks_the_unpinned_form_behind_the_front_face() {
    let script = OVERLAP.replace(r#""to": 300"#, r#""to": 300, "pinned": true"#);
    let mut h = app_at(&script, 0.25);
    h.set_size(vec2(1600.0, 1200.0));
    h.state_mut().edit_family("Overlap");
    h.run();
    view(&mut h, Some(Which::Elevation(Side::Front)));
    let probe = [700.0, 0.0, 150.0];
    hover_family(&mut h, probe);
    assert_eq!(editor(&h).views.stack, [Picked::Form(1), Picked::Form(0)]);
    h.state_mut().select_pinned = false;
    h.run();
    assert_eq!(editor(&h).lit(), Some(Picked::Form(0)));
    let pos = editor(&h).views.screen_of(probe).unwrap();

    let drag_back = |h: &mut Harness<BimApp>, require_box: bool| {
        h.hover_at(pos);
        h.run();
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.run();
        h.hover_at(pos + vec2(24.0, 12.0));
        h.run();
        if require_box {
            assert!(editor(h).boxing(), "the pinned front begins a box when the pointer moves");
        }
        h.hover_at(pos);
        h.run();
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        h.run();
        assert!(!editor(h).boxing(), "the pointer was released where it went down");
    };

    drag_back(&mut h, true);
    let behind_pinned = selected(&h);
    key(&mut h, Key::Escape);
    h.state_mut().select_pinned = true;
    h.run();
    drag_back(&mut h, false);
    assert_eq!(selected(&h), [Picked::Form(1)], "the same gesture selects the front form when it is selectable");
    assert_eq!(behind_pinned, [Picked::Form(0)], "the release selects the lit form behind the pinned front");
}

const COVERED: &str = concat!(
    r#"family {"name": "Covered in Front", "category": "generic", "types": {"T": {}}, "forms": ["#,
    r#"{"profile": [[100,100],[1300,100],[1300,300],[100,300]], "to": 700},"#,
    r#"{"profile": [[450,600],[950,600],[950,900],[450,900]], "from": 170, "to": 480}]}"#,
);
const COVERED_FACE: [f64; 3] = [700.0, 0.0, 320.0];

fn covered_in_front() -> Harness<'static, BimApp> {
    let (mut h, _) = open(COVERED, "Covered in Front");
    view(&mut h, Some(Which::Elevation(Side::Front)));
    hover_family(&mut h, COVERED_FACE);
    assert_eq!(editor(&h).views.stack, [Picked::Form(0), Picked::Form(1)]);
    h
}

fn has_hover_line(h: &Harness<BimApp>, point: [f64; 3]) -> bool {
    let at = editor(h).views.screen_of(point).unwrap();
    let color = crate::style::canvas_pal().hover;
    painted_lines(h).iter().any(|(a, b, c)| *c == color && near_segment(at, *a, *b) < 2.0)
}

#[test]
fn tab_draws_the_outline_of_a_form_completely_covered_in_front() {
    let mut h = covered_in_front();
    assert!(has_hover_line(&h, [700.0, 0.0, 700.0]), "the front form is outlined at its own top");
    key(&mut h, Key::Tab);
    assert_eq!(editor(&h).lit(), Some(Picked::Form(1)));
    assert!(
        has_hover_line(&h, [700.0, 0.0, 480.0]) && has_hover_line(&h, [950.0, 0.0, 320.0]),
        "the covered form is outlined at its top and right side"
    );
}

#[test]
fn dragging_the_tabbed_fully_covered_front_elevation_form_moves_only_its_ends() {
    let mut h = covered_in_front();
    assert!(!h.state().drag_on_selection);
    let before = family(&h);
    key(&mut h, Key::Tab);
    assert_eq!(editor(&h).lit(), Some(Picked::Form(1)));
    drag(&mut h, COVERED_FACE, [0.0, 0.0, 200.0], Modifiers::NONE);
    let after = family(&h);
    assert_eq!(selected(&h), [Picked::Form(1)]);
    assert_eq!(after.forms[0], before.forms[0], "the front extrusion stays put");
    let (Expr::Number(from), Expr::Number(to)) = (&after.forms[1].from, &after.forms[1].to) else { panic!("numeric extrusion ends") };
    assert!(near(*from, 370.0) && near(*to, 680.0), "the covered extrusion's ends moved together: {from}, {to}");
}
