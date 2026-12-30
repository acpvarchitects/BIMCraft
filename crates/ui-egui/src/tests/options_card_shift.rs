//! The Options Bar's card comes with a selection and goes with it, over the view's top left corner, and the view never moves
//! under it, as Revit's Options Bar is a fixed bar: neither the view's rectangle nor what it shows moves, frame by frame, as
//! something is selected and let go. An adaptive family's modelling view (a reference point), a family's plan (a reference
//! plane) and {3D} (a form), the project's plan and {3D} (a wall); in Rev's profile and in the default one. Nor does a family's
//! plan move as a sketch begins and ends, its contextual tab and Draw panel in place of the family's tabs: the ribbon keeps one
//! height from tab to tab, as Revit's does, every panel no higher than a big button.

use super::family_views::{editor, view};
use super::*;
use crate::style::Profile;
use bimcraft_core::adaptive::Definition;
use bimcraft_core::family::Category;
use bimcraft_core::family::views::Which;
use egui::{PanelState, Rect};

/// A box from Ref. Level to 2 m, and a reference plane of its own, Edge, west of it.
const BOX_FAMILY: &str = r#"family {"name": "Box", "category": "generic", "types": {"T": {}}, "forms": [{"profile": [[500, 300], [1000, 300], [1000, 600], [500, 600]], "to": 2000}], "ref_planes": [{"name": "Edge", "start": [-400, -2000, 0], "end": [-400, 2000, 0], "up": [0, 0, 1]}]}"#;

/// Where everything round the view stands in a frame, and where a fixed point of the model shows on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    /// The view's rectangle as the window keeps it, and the pane the central panel gave.
    view: Rect,
    pane: Rect,
    /// The canvas as the view drew it, and a fixed point of the model on it.
    canvas: Rect,
    point: Pos2,
    /// The ribbon's height, the widths of the palettes docked left and right of the view, and the foot of the view's tabs.
    ribbon: f32,
    left: f32,
    right: f32,
    tabs_foot: f32,
    /// The Options Bar's card, nothing while it is away.
    options: Rect,
}

fn seen(h: &Harness<BimApp>, canvas: Rect, point: Pos2) -> Seen {
    let s = h.state();
    // The palettes docked this frame, by their headers: those left of the pane and those right of it.
    let docked = |side: f32| {
        let headers = s.drop_headers.iter().filter(|(_, r, floating)| !floating && (r.center().x - s.pane.center().x) * side > 0.0);
        headers.map(|(_, r, _)| r.width()).fold(0.0, f32::max)
    };
    Seen {
        view: s.view_rect,
        pane: s.pane,
        canvas,
        point,
        ribbon: PanelState::load(&h.ctx, egui::Id::new("ribbon")).map_or(0.0, |p| p.outer_rect.height()),
        left: docked(-1.0),
        right: docked(1.0),
        tabs_foot: s.tabs_foot,
        options: s.options_rect,
    }
}

/// The adaptive family's modelling view: its canvas, and the family's origin on it.
fn modelling_view(h: &Harness<BimApp>) -> Seen {
    let m = &h.state().active_family().expect("a family open").modeller;
    seen(h, m.rect, m.screen([0.0; 3]))
}

/// A family's plan: the pane it was drawn in, and the box's corner on it.
fn family_plan(h: &Harness<BimApp>) -> Seen {
    let v = &editor(h).views;
    seen(h, v.pane.unwrap_or(Rect::NOTHING), v.screen_of([500.0, 300.0, 0.0]).unwrap_or(Pos2::ZERO))
}

/// A family's {3D}: where it was drawn, and the box's corner on it.
fn family_3d(h: &Harness<BimApp>) -> Seen {
    seen(h, editor(h).orbit.rect, h.state().family_screen3([500.0, 300.0, 0.0]).unwrap_or(Pos2::ZERO))
}

/// The project's plan: where it was drawn, and the house's middle on it.
fn project_plan(h: &Harness<BimApp>) -> Seen {
    seen(h, h.state().canvas.rect, h.state().screen(P2(4000.0, 3000.0)))
}

/// The project's {3D}: where it was drawn, and the house's middle on the floor.
fn project_3d(h: &Harness<BimApp>) -> Seen {
    seen(h, h.state().orbit.rect, h.state().screen3([4000.0, 3000.0, 0.0]))
}

/// A primary click at `pos` queued, the pointer brought there first.
fn queue_click(h: &mut Harness<BimApp>, pos: Pos2) {
    h.hover_at(pos);
    h.run();
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    }
}

/// Of the frames `after`, those in which the view, its canvas or the model point on it stood elsewhere than `before`: each run
/// of frames that stood alike, said once.
fn moved(what: &str, before: &Seen, after: &[Seen]) -> Vec<String> {
    let mut runs: Vec<(usize, usize, Seen)> = Vec::new();
    for (i, s) in after.iter().enumerate() {
        match runs.last_mut() {
            Some((_, end, was)) if was == s => *end = i,
            _ => runs.push((i, i, *s)),
        }
    }
    runs.into_iter()
        .filter(|(_, _, s)| s.view != before.view || s.canvas != before.canvas || s.point.distance(before.point) > 0.01)
        .map(|(first, last, s)| {
            format!(
                "{what}, frames {first} to {last}: the canvas {:?} -> {:?}, the view {:?} -> {:?}, the model point moved by {:?}; the ribbon {} -> {} high, the palettes docked {} | {} -> {} | {} wide, the tabs' foot {} -> {}, the card {:?}",
                before.canvas,
                s.canvas,
                before.view,
                s.view,
                s.point - before.point,
                before.ribbon,
                s.ribbon,
                before.left,
                before.right,
                s.left,
                s.right,
                before.tabs_foot,
                s.tabs_foot,
                s.options,
            )
        })
        .collect()
}

/// What `act` queues taken by the window frame by frame (a frame an event, a dozen more, then settled), each frame against
/// `before`: every one that moved goes into `shifts`; the last is given back.
fn watch(
    what: &str,
    h: &mut Harness<BimApp>,
    look: fn(&Harness<BimApp>) -> Seen,
    before: &Seen,
    act: impl FnOnce(&mut Harness<BimApp>),
    shifts: &mut Vec<String>,
) -> Seen {
    act(h);
    let mut after = Vec::new();
    for _ in 0..12 {
        h.step();
        after.push(look(h));
    }
    h.run();
    after.push(look(h));
    shifts.extend(moved(what, before, &after));
    after.last().copied().unwrap_or(*before)
}

/// An adaptive family open in its document in `profile`, on a screen `size`.
fn adaptive(profile: Profile, size: egui::Vec2) -> Harness<'static, BimApp> {
    let mut h = harness("", 0.25, profile);
    h.set_size(size);
    h.state_mut().new_family(Category::Generic);
    if let Some(ed) = h.state_mut().active_family_mut() {
        ed.adaptive = Some(Definition::default());
    }
    h.run();
    h
}

fn modeller_selection(h: &Harness<BimApp>) -> Vec<String> {
    h.state().active_family().map(|e| e.modeller.selection.clone()).unwrap_or_default()
}

/// Where model point `p` shows in the modelling view.
fn modelling_screen(h: &Harness<BimApp>, p: [f64; 3]) -> Pos2 {
    h.state().active_family().map(|e| e.modeller.screen(p)).expect("the modelling view")
}

#[test]
fn an_adaptive_familys_modelling_view_never_moves_as_the_options_bar_comes_and_goes() {
    const POINT: [f64; 3] = [500.0, 500.0, 0.0];
    const NOTHING: [f64; 3] = [-900.0, -900.0, 0.0];
    let (mut shifts, mut notes) = (Vec::new(), Vec::new());
    for profile in [Profile::Rev, Profile::BimCraft] {
        for size in [vec2(1800.0, 1000.0), vec2(1280.0, 800.0)] {
            let case = format!("adaptive {profile:?} {}x{}", size.x, size.y);
            let mut h = adaptive(profile, size);
            // A reference point placed with Point Element (taken up as its button does, wherever a narrow ribbon has put the
            // button), then Modify (Escape) and nothing selected (a click on nothing): the ribbon back on Create, the tool's.
            if let Some(ed) = h.state_mut().active_family_mut() {
                ed.modeller.tool = crate::adaptive_view::Draw::Point;
            }
            h.run();
            let at = modelling_screen(&h, POINT);
            click_at(&mut h, at);
            key(&mut h, Key::Escape);
            let at = modelling_screen(&h, NOTHING);
            click_at(&mut h, at);
            h.run();
            assert!(modeller_selection(&h).is_empty(), "{case}: nothing selected");
            assert_eq!(h.state().active_family().map(|e| e.doc_tab), Some(crate::editor::DocTab::Create), "{case}: on Create");
            let before = modelling_view(&h);
            assert!(!before.options.is_positive(), "{case}: no card while nothing is selected: {before:?}");
            // Where the Create tab's panels have their names: under their tools, so the lowest name is the tallest panel's.
            let names: Vec<(&str, Option<f32>)> = ["Select", "Properties", "Draw", "Work Plane", "Forms", "Test Placement"]
                .into_iter()
                .map(|n| (n, crate::ribbon::name_rect(&h.ctx, n).map(|r| r.top())))
                .collect();
            notes.push(format!("{case}: the tops of the Create tab's panels' names: {names:?}"));
            // The point clicked: selected, its card on the Options Bar.
            let what = format!("{case}, the point selected");
            let selected = watch(
                &what,
                &mut h,
                modelling_view,
                &before,
                |h| {
                    let at = modelling_screen(h, POINT);
                    queue_click(h, at);
                },
                &mut shifts,
            );
            assert_eq!(modeller_selection(&h).len(), 1, "{case}: the point selected");
            assert!(selected.options.is_positive(), "{case}: the card shows: {selected:?}");
            // Escape, as in Revit; then, where Escape kept it, a click on nothing.
            let what = format!("{case}, Escape");
            watch(&what, &mut h, modelling_view, &before, |h| h.key_press(Key::Escape), &mut shifts);
            if !modeller_selection(&h).is_empty() {
                notes.push(format!("{case}: Escape kept the point selected"));
                let what = format!("{case}, a click on nothing");
                watch(
                    &what,
                    &mut h,
                    modelling_view,
                    &before,
                    |h| {
                        let at = modelling_screen(h, NOTHING);
                        queue_click(h, at);
                    },
                    &mut shifts,
                );
            }
            assert!(modeller_selection(&h).is_empty(), "{case}: let go");
            assert!(!modelling_view(&h).options.is_positive(), "{case}: the card has gone");
        }
    }
    assert!(shifts.is_empty(), "the modelling view moved:\n{}\n\n{}", shifts.join("\n"), notes.join("\n"));
}

#[test]
fn a_familys_plan_and_3d_never_move_as_the_options_bar_comes_and_goes() {
    let mut shifts = Vec::new();
    for profile in [Profile::Rev, Profile::BimCraft] {
        let mut h = harness(BOX_FAMILY, 0.25, profile);
        h.set_size(vec2(1600.0, 1000.0));
        h.state_mut().edit_family("Box");
        h.run();
        // The plan: the plane Edge selected, then let go with Escape.
        view(&mut h, Some(Which::Plan));
        h.run();
        let case = format!("family plan {profile:?}");
        let before = family_plan(&h);
        assert!(!before.options.is_positive(), "{case}: no card while nothing is selected: {before:?}");
        let what = format!("{case}, the plane selected");
        let at = editor(&h).views.screen_of([-400.0, -1000.0, 0.0]).expect("a view shown");
        let selected = watch(&what, &mut h, family_plan, &before, |h| queue_click(h, at), &mut shifts);
        assert!(editor(&h).selected_plane().is_some(), "{case}: Edge selected");
        assert!(selected.options.is_positive(), "{case}: the card shows: {selected:?}");
        let what = format!("{case}, Escape");
        let dropped = watch(&what, &mut h, family_plan, &before, |h| h.key_press(Key::Escape), &mut shifts);
        assert!(editor(&h).selected_plane().is_none() && !dropped.options.is_positive(), "{case}: let go");
        // {3D}: the box selected, then let go.
        view(&mut h, None);
        for _ in 0..3 {
            h.run();
        }
        let case = format!("family 3D {profile:?}");
        let before = family_3d(&h);
        let what = format!("{case}, the box selected");
        let at = h.state().family_screen3([750.0, 450.0, 2000.0]).expect("{3D} drawn");
        let selected = watch(&what, &mut h, family_3d, &before, |h| queue_click(h, at), &mut shifts);
        assert_eq!(editor(&h).selected_form(), Some(0), "{case}: the box selected");
        assert!(selected.options.is_positive(), "{case}: the card shows: {selected:?}");
        let what = format!("{case}, Escape");
        let dropped = watch(&what, &mut h, family_3d, &before, |h| h.key_press(Key::Escape), &mut shifts);
        assert!(editor(&h).selected_form().is_none() && !dropped.options.is_positive(), "{case}: let go");
    }
    assert!(shifts.is_empty(), "a family's view moved:\n{}", shifts.join("\n"));
}

/// A button of the ribbon pressed, as a user does.
fn press_button(h: &mut Harness<BimApp>, label: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::Button, label).click();
}

#[test]
fn a_familys_sketch_never_moves_its_plan_as_its_tab_and_tools_come_and_go() {
    let mut shifts = Vec::new();
    for profile in [Profile::Rev, Profile::BimCraft] {
        let mut h = harness(BOX_FAMILY, 0.25, profile);
        h.set_size(vec2(1600.0, 1000.0));
        h.state_mut().edit_family("Box");
        h.run();
        view(&mut h, Some(Which::Plan));
        h.run();
        let case = format!("family sketch {profile:?}");
        let before = family_plan(&h);
        // Create > Revolve: sketch mode, its contextual tab alone, with the Draw panel's gallery and the Options Bar's card.
        let what = format!("{case}, Revolve");
        watch(&what, &mut h, family_plan, &before, |h| press_button(h, "Revolve"), &mut shifts);
        assert!(editor(&h).sketching(), "{case}: sketching");
        // Axis Line, the gallery down to Line and Pick Lines; Boundary Line, the gallery whole again.
        for label in ["Axis Line", "Boundary Line"] {
            let what = format!("{case}, {label}");
            watch(&what, &mut h, family_plan, &before, |h| press_button(h, label), &mut shifts);
        }
        // Cancel Edit Mode: the family's tabs again.
        let what = format!("{case}, Cancel Edit Mode");
        watch(&what, &mut h, family_plan, &before, |h| press_button(h, "Cancel Edit Mode"), &mut shifts);
        assert!(!editor(&h).sketching(), "{case}: the sketch left");
    }
    assert!(shifts.is_empty(), "a family's sketch moved its plan:\n{}", shifts.join("\n"));
}

#[test]
fn the_projects_plan_and_3d_never_move_as_the_options_bar_comes_and_goes() {
    let mut shifts = Vec::new();
    for profile in [Profile::Rev, Profile::BimCraft] {
        let mut h = harness(BOX, 0.25, profile);
        let case = format!("project plan {profile:?}");
        let before = project_plan(&h);
        assert!(!before.options.is_positive(), "{case}: no card while nothing is selected: {before:?}");
        let what = format!("{case}, the wall selected");
        let at = h.state().screen(P2(0.0, 3000.0));
        let selected = watch(&what, &mut h, project_plan, &before, |h| queue_click(h, at), &mut shifts);
        assert_eq!(h.state().selection.len(), 1, "{case}: the wall selected");
        assert!(selected.options.is_positive(), "{case}: the card shows: {selected:?}");
        let what = format!("{case}, Escape");
        let dropped = watch(&what, &mut h, project_plan, &before, |h| h.key_press(Key::Escape), &mut shifts);
        assert!(h.state().selection.is_empty() && !dropped.options.is_positive(), "{case}: let go");
        // {3D}, looking at the south wall's face.
        let _ = h.state_mut().run("camera", json!({"view": "{3D}", "eye": [-6000.0, -9000.0, 6000.0], "target": [4000.0, 3000.0, 1500.0]}));
        h.state_mut().open_3d(None);
        for _ in 0..10 {
            h.run();
            if h.state().orbit.camera.is_some() && h.state().orbit.rect.width() > 1.0 {
                break;
            }
        }
        let case = format!("project 3D {profile:?}");
        let before = project_3d(&h);
        let what = format!("{case}, the wall selected");
        let at = h.state().screen3([4000.0, -100.0, 1500.0]);
        let selected = watch(&what, &mut h, project_3d, &before, |h| queue_click(h, at), &mut shifts);
        assert_eq!(h.state().selection.len(), 1, "{case}: the wall selected");
        assert!(selected.options.is_positive(), "{case}: the card shows: {selected:?}");
        let what = format!("{case}, Escape");
        let dropped = watch(&what, &mut h, project_3d, &before, |h| h.key_press(Key::Escape), &mut shifts);
        assert!(h.state().selection.is_empty() && !dropped.options.is_positive(), "{case}: let go");
    }
    assert!(shifts.is_empty(), "the project's view moved:\n{}", shifts.join("\n"));
}
