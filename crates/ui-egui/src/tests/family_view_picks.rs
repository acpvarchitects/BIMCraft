//! GEO-2c-2e: in the family document's plan, zoomed in on a curve the plan draws finer than its default chords (GEO-2c), a
//! click selects the form where the plan draws it: inside the circle but outside a default chord, by its face; on the circle
//! drawn, by its edge. Neither click is near a default chord.
use super::family_box_select::selected;
use super::family_views::{click_family, editor, open, view};
use super::*;
use crate::editor::select_box::Picked;
use bimcraft_core::family::views::Which;

/// A drum 2 m across, through the plan's cut.
const ROUND: &str = r#"family {"name": "Round", "category": "generic", "types": {"T": {}}, "forms": [{"sketch": [{"centre": [0, 0], "radius": 1000}], "from": 0, "to": 2000}]}"#;

pub(super) const JAMB_AND_FLANGE: &str = r#"family {"name":"Jamb and flange","category":"window","parameters":[{"name":"Width","value":1200},{"name":"Height","value":1500}],"types":{"A":{}},"forms":[{"profile":[[440,-30],[560,-30],[560,30],[440,30]],"from":400,"to":1000},{"profile":[[420,240],[860,240],[860,280],[420,280]],"from":400,"to":1000}]}"#;

/// How many points on screen a millimetre of the plan shown is, at `q`.
fn scale_at(h: &Harness<BimApp>, q: [f64; 3]) -> f32 {
    let views = &editor(h).views;
    let (a, b) = (views.screen_of(q).expect("the plan shown"), views.screen_of([q[0] + 1.0, q[1], q[2]]).expect("the plan shown"));
    a.distance(b)
}

#[test]
fn zoomed_in_on_a_curve_a_click_where_the_plan_draws_it_selects_the_form() {
    let mut h = if std::env::var_os("BIMCRAFT_FAMILY_PICK_DUMP").is_some() {
        let mut h = app(ROUND);
        h.set_size(vec2(1600.0, 1200.0));
        h.state_mut().edit_family("Round");
        h.run();
        h
    } else {
        open(ROUND, "Round").0
    };
    view(&mut h, Some(Which::Plan));
    // A default chord's middle is 4.8 mm inside the circle: halfway across that gap, and on the circle.
    let (sin, cos) = (std::f64::consts::PI / 32.0).sin_cos();
    let (inside, on) = ([cos * 997.6, sin * 997.6, 0.0], [cos * 1000.0, sin * 1000.0, 0.0]);
    // Zoom In Region round it, as far as the view zooms (50 times its fit): a millimetre some 8 points on screen, so the default
    // chord is some 19 points from either click, well past the reach of a pick.
    for _ in 0..4 {
        if scale_at(&h, inside) > 7.5 {
            break;
        }
        let c = editor(&h).views.screen_of(inside).expect("the plan shown");
        shortcut(&mut h, "ZR");
        drag_screen(&mut h, c + vec2(-60.0, -45.0), c + vec2(60.0, 45.0), PointerButton::Primary);
        h.run();
    }
    let scale = scale_at(&h, inside);
    assert!(scale > 6.0, "zoomed in: {scale} points a mm");
    for (by_face, at) in [(true, inside), (false, on)] {
        h.state_mut().select_by_face = by_face;
        h.run();
        key(&mut h, Key::Escape);
        click_family(&mut h, at);
        assert_eq!(selected(&h), vec![Picked::Form(0)], "a click at {at:?}, by face {by_face}, at {scale} points a mm");
        capture_pick(&mut h, if by_face { "round-plan-inside" } else { "round-plan-edge" });
    }
}

/// Save the actual desktop view while it still shows the result of the click or crossing.
fn capture_pick(h: &mut Harness<BimApp>, state: &str) {
    let Some(folder) = std::env::var_os("BIMCRAFT_FAMILY_PICK_DUMP") else { return };
    let folder = std::path::Path::new(&folder);
    std::fs::create_dir_all(folder).unwrap();
    for (name, theme, light_canvas) in
        [("light", egui::Theme::Light, false), ("dark", egui::Theme::Dark, false), ("dark-light", egui::Theme::Dark, true)]
    {
        h.ctx.set_theme(theme);
        h.state_mut().light_canvas = light_canvas;
        h.run();
        h.run();
        h.render().unwrap().save(folder.join(format!("{state}-{name}.png"))).unwrap();
    }
}

fn open_pick_view(script: &str, name: &str, which: Which) -> Harness<'static, BimApp> {
    let mut h = app(script);
    h.set_size(vec2(1600.0, 1000.0));
    h.state_mut().edit_family(name);
    h.run();
    view(&mut h, Some(which));
    h
}

/// Centre a detail on the canvas so the ordinary pick tolerance can distinguish close parallel edges.
fn zoom_to_detail(h: &mut Harness<BimApp>, at: [f64; 3]) {
    let point = editor(h).views.screen_of(at).unwrap();
    shortcut(h, "ZR");
    drag_screen(h, point - vec2(130.0, 100.0), point + vec2(130.0, 100.0), PointerButton::Primary);
    h.run();
}

#[test]
fn hiding_walls_keeps_the_zoomed_front_elevation_on_the_same_detail() {
    let mut h = open_pick_view(JAMB_AND_FLANGE, "Jamb and flange", Which::Elevation(bimcraft_core::family::views::Side::Front));
    h.state_mut().select_by_face = true;
    let flange = [750., 0., 700.];
    let measure = |h: &Harness<BimApp>| {
        let v = &editor(h).views;
        let at = v.screen_of(flange).unwrap();
        let across = v.screen_of([flange[0] + 100., flange[1], flange[2]]).unwrap();
        (at, at.distance(across) / 100.)
    };
    let (_, wall_fit) = measure(&h);
    zoom_to_detail(&mut h, [620., 0., 700.]);
    let (before, scale) = measure(&h);
    let pane = editor(&h).views.pane.unwrap();
    assert!(pane.contains(before) && scale > wall_fit, "the flange projects inside the zoomed pane before VG");
    capture_pick(&mut h, "zoomed-elevation-before-vg");
    shortcut(&mut h, "VG");
    pick(&mut h, Role::CheckBox, "Walls");
    press(&mut h, "OK");
    let (after, new_scale) = measure(&h);
    capture_pick(&mut h, "zoomed-elevation-after-vg");
    println!("front elevation flange: {before:?} at {scale:.6} points/mm before VG, {after:?} at {new_scale:.6} after VG; pane {pane:?}");
    assert!(pane.contains(after), "the flange remains inside the pane at {after:?}");
    assert!(after.distance(before) * h.ctx.pixels_per_point() <= 1., "the flange moved from {before:?} to {after:?}");
    assert!((new_scale - scale).abs() < 1e-5, "scale changed from {scale} to {new_scale}");
    click_at(&mut h, before);
    assert_eq!(selected(&h), [Picked::Form(1)], "hiding Walls exposes the flange under the original screen point");
    shortcut(&mut h, "ZF");
    h.run();
    let (_, hidden_fit) = measure(&h);
    assert!(hidden_fit > wall_fit, "Zoom to Fit fits the visible family again after hiding the larger wall");
    h.set_size(vec2(1200., 800.));
    h.run();
    let (_, resized_fit) = measure(&h);
    assert!(resized_fit < hidden_fit, "the smaller pane refits the family");
}

#[test]
fn reviewer_previous_zoom_restores_the_zoomed_front_elevation_after_hiding_walls() {
    let mut h = open_pick_view(JAMB_AND_FLANGE, "Jamb and flange", Which::Elevation(bimcraft_core::family::views::Side::Front));
    let measure = |h: &Harness<BimApp>| {
        let view = &editor(h).views;
        let flange = view.screen_of([750., 0., 700.]).unwrap();
        let across = view.screen_of([850., 0., 700.]).unwrap();
        (flange, flange.distance(across) / 100.)
    };
    zoom_to_detail(&mut h, [620., 0., 700.]);
    shortcut(&mut h, "VG");
    pick(&mut h, Role::CheckBox, "Walls");
    press(&mut h, "OK");
    let (before, before_scale) = measure(&h);
    shortcut(&mut h, "ZF");
    h.run();
    let (fitted, fitted_scale) = measure(&h);
    shortcut(&mut h, "ZP");
    h.run();
    let (previous, previous_scale) = measure(&h);
    println!(
        "Flange after hiding Walls: {before:?} at {before_scale:.6} points/mm before ZF, \
         {fitted:?} at {fitted_scale:.6} after ZF, {previous:?} at {previous_scale:.6} after ZP"
    );
    assert!(fitted.distance(before) > 1., "Zoom to Fit should change the view");
    assert!(
        previous.distance(before) * h.ctx.pixels_per_point() <= 1. && (previous_scale - before_scale).abs() < 1e-5,
        "Previous Pan/Zoom should restore the screen position and scale from before Zoom to Fit"
    );
}

#[test]
fn reviewer_previous_zoom_restores_the_initial_front_elevation_after_hiding_walls() {
    let mut h = open_pick_view(JAMB_AND_FLANGE, "Jamb and flange", Which::Elevation(bimcraft_core::family::views::Side::Front));
    let measure = |h: &Harness<BimApp>| {
        let view = &editor(h).views;
        let flange = view.screen_of([750., 0., 700.]).unwrap();
        let across = view.screen_of([850., 0., 700.]).unwrap();
        (flange, flange.distance(across) / 100.)
    };
    shortcut(&mut h, "VG");
    pick(&mut h, Role::CheckBox, "Walls");
    press(&mut h, "OK");
    let (before, before_scale) = measure(&h);
    shortcut(&mut h, "ZF");
    h.run();
    let (fitted, fitted_scale) = measure(&h);
    shortcut(&mut h, "ZP");
    h.run();
    let (previous, previous_scale) = measure(&h);
    println!(
        "Initially fitted flange after hiding Walls: {before:?} at {before_scale:.6} points/mm before ZF, \
         {fitted:?} at {fitted_scale:.6} after ZF, {previous:?} at {previous_scale:.6} after ZP"
    );
    assert!(fitted.distance(before) > 1., "Zoom to Fit should change the view");
    assert!(
        previous.distance(before) * h.ctx.pixels_per_point() <= 1. && (previous_scale - before_scale).abs() < 1e-5,
        "Previous Pan/Zoom should restore the screen position and scale from before Zoom to Fit"
    );
}

#[test]
fn previous_zoom_refreshes_tab_candidates_under_a_stationary_pointer() {
    let mut h = open_pick_view(JAMB_AND_FLANGE, "Jamb and flange", Which::Elevation(bimcraft_core::family::views::Side::Front));
    h.state_mut().select_by_face = true;
    shortcut(&mut h, "VG");
    pick(&mut h, Role::CheckBox, "Walls");
    press(&mut h, "OK");

    // The jamb and the flange overlap here in the original frame, which still fits the hidden wall.
    let at = editor(&h).views.screen_of([500., 0., 700.]).unwrap();
    h.hover_at(at);
    h.run();
    let before = editor(&h).views.stack.clone();
    let [Picked::Form(_), Picked::Form(next)] = before.as_slice() else {
        panic!("expected both forms under the pointer: {before:?}");
    };

    shortcut(&mut h, "ZF");
    // Refresh the fitted view's candidates, then leave the pointer still while Previous restores the old frame.
    h.hover_at(at + vec2(10., 0.));
    h.run();
    h.hover_at(at);
    h.run();
    assert_ne!(editor(&h).views.stack, before, "the refitted view must offer different candidates at the same pixel");

    shortcut(&mut h, "ZP");
    h.run();
    assert_eq!(editor(&h).views.stack, before, "the restored projection must refresh the stack without pointer motion");
    key(&mut h, Key::Tab);
    assert_eq!(editor(&h).lit_name(), Some(format!("{}. Extrusion", next + 1)));
    click_at(&mut h, at);
    assert_eq!(selected(&h), [Picked::Form(*next)]);
}

#[test]
fn a_wall_in_the_front_elevation_hides_the_flange_until_its_category_is_hidden() {
    let mut h = open_pick_view(JAMB_AND_FLANGE, "Jamb and flange", Which::Elevation(bimcraft_core::family::views::Side::Front));
    h.state_mut().select_by_face = true;
    zoom_to_detail(&mut h, [620., 0., 700.]);
    click_family(&mut h, [500., 0., 700.]);
    let jamb = selected(&h);
    capture_pick(&mut h, "visible-jamb");
    click_family(&mut h, [750., 0., 700.]);
    let concealed = selected(&h);
    capture_pick(&mut h, "flange-behind-wall");
    shortcut(&mut h, "VG");
    pick(&mut h, Role::CheckBox, "Walls");
    press(&mut h, "OK");
    // The elevation frames what it shows, the wall's 5 m among it: hidden, the frame shrinks and the zoomed frame moves off the
    // family (as on followups, apart from GEO-2c-2e). Zoomed to the same detail again, the same click.
    shortcut(&mut h, "ZF");
    zoom_to_detail(&mut h, [620., 0., 700.]);
    let pane = editor(&h).views.pane.expect("a view shown");
    assert!(pane.contains(editor(&h).views.screen_of([750., 0., 700.]).unwrap()), "the flange's point is on the canvas");
    click_family(&mut h, [750., 0., 700.]);
    let revealed = selected(&h);
    capture_pick(&mut h, "flange-with-wall-hidden");
    assert_eq!(jamb, [Picked::Form(0)], "the material inside the opening");
    assert!(!concealed.contains(&Picked::Form(1)), "the host covers the rear flange");
    assert_eq!(revealed, [Picked::Form(1)], "the same click after hiding Walls");
}

#[test]
fn a_crossing_over_a_rear_forms_edge_selects_its_exposed_portion_only() {
    let script = r#"family {"name":"Panels","category":"generic","types":{"A":{}},"forms":[{"profile":[[-200,-80],[140,-80],[140,-50],[-200,-50]],"from":-100,"to":140},{"profile":[[-100,350],[300,350],[300,375],[-100,375]],"from":-75,"to":115}]}"#;
    let mut h = open_pick_view(script, "Panels", Which::Elevation(bimcraft_core::family::views::Side::Front));
    h.state_mut().select_by_face = false;
    zoom_to_detail(&mut h, [110., 0., 100.]);
    let mut selections = Vec::new();
    for (name, x) in [("rear-edge-covered", 30.), ("rear-edge-exposed", 205.)] {
        key(&mut h, Key::Escape);
        super::family_box_select::boxed(&mut h, [x + 18., 350., 132.], [x - 18., 350., 99.], Modifiers::NONE);
        selections.push(selected(&h));
        capture_pick(&mut h, name);
    }
    assert!(!selections[0].contains(&Picked::Form(1)), "the crossing is entirely behind the front panel");
    assert_eq!(selections[1], [Picked::Form(1)], "the rear edge beyond the front panel");
}

#[test]
fn a_window_plan_can_pick_its_sill_between_the_two_closed_tiers() {
    let script = r#"family {"name":"Window tiers","category":"window","parameters":[{"name":"Width","value":1200},{"name":"Height","value":1800}],"types":{"T":{}},"forms":[{"profile":[[-300,-80],[300,-80],[300,80],[-300,80]],"from":100,"to":1700},{"profile":[[-500,-150],[500,-150],[500,150],[-500,150]],"from":800,"to":1450,"void":true,"cuts":"forms"},{"profile":[[-450,-15],[450,-15],[450,15],[-450,15]],"from":950,"to":1000}]}"#;
    let mut h = open_pick_view(script, "Window tiers", Which::Plan);
    h.state_mut().select_by_face = true;
    let inside = [160., 8., 0.];
    zoom_to_detail(&mut h, inside);
    zoom_to_detail(&mut h, inside);
    click_family(&mut h, inside);
    let hit = selected(&h);
    capture_pick(&mut h, "sill-in-gap");
    assert_eq!(hit, [Picked::Form(2)], "the sill takes the click in the gap");
}
