//! Load into Project from a family document, as Revit's does it, in the Rev profile. The project's window comes forward at its
//! last active view. A family the project didn't have loads with no question, and its placement starts at once: Modify | Place
//! Component with the family's type, an adaptive component's points then clicked in number order. A family the project has,
//! defined otherwise, asks first (Family Already Exists); overwritten, the project comes forward with its instances updated,
//! and nothing is placed. Load into Project and Close does the same and closes the family's document. Revit shows no "loaded"
//! message: the cue is the project coming forward, and the placement tool. A load refused says why where it is seen, over the
//! view or in the status bar, not only at the foot of a palette.
use super::*;
use bimcraft_core::adaptive::Definition;

const EXISTS: &str = "Family Already Exists";
const VALUES: &str = "Overwrite the existing version and its parameter values";

/// The project, in a window wide enough for a family document's ribbon and its adaptive view, and the title of its view in
/// front: the one Load into Project brings back.
fn project() -> (Harness<'static, BimApp>, String) {
    let mut h = app("");
    h.set_size(vec2(1800., 1000.));
    h.run();
    assert!(h.state().active_family().is_none(), "the project's own view is in front");
    let front = front(&h);
    (h, front)
}

/// The title of the view in front: the project's ("Floor Plan: Level 1") or a family document's ("Family1 - 3D View: {3D}").
fn front(h: &Harness<BimApp>) -> String {
    let app = h.state();
    app.view_title(app.sheet)
}

/// The project's families, by name.
fn families(h: &Harness<BimApp>) -> Vec<String> {
    h.state().session.model.families.keys().cloned().collect()
}

/// File > New > Family…, Generic, as Revit's New Family from the Generic Model template: the family's name as the app gave it
/// ("Family1"), and its first type, the one the starter has.
fn new_generic(h: &mut Harness<BimApp>) -> (String, String) {
    new_family_of(h, "Generic");
    let ed = h.state().active_family().expect("New Family opens the family's document");
    let family = ed.draft_family().expect("the new family is sound");
    assert!(!family.forms.is_empty(), "the Generic starter has a form, its box");
    let first = family.types.keys().next().cloned().expect("a new family has a type");
    (ed.title().to_string(), first)
}

/// Manage > Make Family Adaptive, on the family document's ribbon.
fn make_family_adaptive(h: &mut Harness<BimApp>) {
    press(h, "Manage");
    press(h, "Make Family Adaptive");
    assert!(h.state().active_family().is_some_and(|ed| ed.adaptive.is_some()), "the family is adaptive");
}

fn definition(h: &Harness<BimApp>) -> Definition {
    h.state().active_family().and_then(|e| e.adaptive.clone()).expect("an adaptive family in the editor")
}

/// A click in the adaptive family's modelling view at model point `p`, holding `modifiers` (as `adaptive_modelling`'s).
fn click_model(h: &mut Harness<BimApp>, p: [f64; 3], modifiers: Modifiers) {
    let pos = h.state().active_family().map(|e| e.modeller.screen(p)).expect("a family document");
    h.hover_at(pos);
    h.run();
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers });
    }
    h.run();
}

/// The Forms panel's tools, on the Create tab and on the contextual tab while lines are selected.
const FORMS: [&str; 7] = ["Extrusion", "Patch", "Loft", "Sweep", "Revolve", "Swept Blend", "Void Forms"];

/// A button of the family document's ribbon, as `adaptive_modelling`'s `tool` finds it: Point and Line on the Create tab, a
/// form on the tab in front or else on the Create tab, the Modify tool under the Modify tab, the rest the topmost of the name.
fn tool(h: &mut Harness<BimApp>, label: &str) {
    let lowest = |h: &Harness<BimApp>, label: &str| {
        h.get_all_by_label(label).map(|n| n.rect().center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no {label}"))
    };
    let topmost = |h: &Harness<BimApp>, label: &str| {
        h.get_all_by_label(label).map(|n| n.rect().center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no {label}"))
    };
    let label = if label == "Point" { "Point Element" } else { label };
    let form = FORMS.contains(&label);
    if matches!(label, "Point Element" | "Line") || (form && h.query_all_by_label(label).next().is_none()) {
        let tab = topmost(h, "Create");
        click_at(h, tab);
    }
    let at = if label == "Modify" { lowest(h, label) } else { topmost(h, label) };
    click_at(h, at);
}

const CORNERS: [[f64; 3]; 4] = [[0., 0., 0.], [2000., 0., 0.], [2000., 1500., 0.], [0., 1500., 0.]];

/// In an adaptive family's document, a panel modelled as one models it in Revit: four points clicked, a closed line drawn
/// through them and extruded, then the points made adaptive in order, 1 to 4.
fn panel_drawn(h: &mut Harness<BimApp>) {
    tool(h, "Point");
    for p in CORNERS {
        click_model(h, p, Modifiers::NONE);
    }
    tool(h, "Line");
    for p in CORNERS.iter().chain(&CORNERS[..1]) {
        click_model(h, *p, Modifiers::NONE);
    }
    tool(h, "Extrusion");
    tool(h, "Modify");
    click_model(h, CORNERS[0], Modifiers::NONE);
    for p in &CORNERS[1..] {
        click_model(h, *p, Modifiers::CTRL);
    }
    tool(h, "Make Adaptive");
    let d = definition(h);
    assert_eq!(d.next_number(), 5, "four placement points, numbered 1 to 4: {:?}", d.nodes);
    assert!(d.nodes.iter().any(|n| n.is_form()), "and a form: {:?}", d.nodes);
}

/// What the window shows once a load is done, as a user reads it off the screen.
#[derive(Debug, PartialEq)]
struct Seen {
    /// The project has the family, under the document's name.
    in_project: bool,
    /// The title of the view in front.
    front: String,
    /// The project's tool in hand.
    tool: Tool,
    /// The family and the type the Component tool holds.
    component: Option<(String, String)>,
    /// How many points adaptive placement asks for: none unless the Component tool places an adaptive family.
    adaptive_points: Option<u32>,
    /// The ribbon's contextual tab says Modify | Place Component.
    place_component_tab: bool,
    /// The family documents still open.
    documents: usize,
}

fn seen(h: &Harness<BimApp>, family: &str) -> Seen {
    let app = h.state();
    Seen {
        in_project: app.session.model.families.contains_key(family),
        front: front(h),
        tool: app.tool.clone(),
        component: app.component.clone(),
        adaptive_points: app.adaptive_count(),
        place_component_tab: h.query_all_by_label("Modify | Place Component").next().is_some(),
        documents: app.families.len(),
    }
}

/// What placing `family`'s type `first` looks like once it is loaded: the project's last view `front` in front, the Component
/// tool holding the family (`points` its adaptive points), and `documents` family documents still open.
fn placing(family: &str, first: &str, front: &str, points: Option<u32>, documents: usize) -> Seen {
    Seen {
        in_project: true,
        front: front.to_string(),
        tool: Tool::Component,
        component: Some((family.to_string(), first.to_string())),
        adaptive_points: points,
        place_component_tab: true,
        documents,
    }
}

/// A new family loaded, as in Revit: the project's last view comes forward with Modify | Place Component holding the family's
/// type. The family's document stays open behind it.
#[test]
fn load_into_project_of_a_new_family_brings_the_projects_last_view_forward_placing_its_type() {
    let (mut h, project_view) = project();
    let (name, first) = new_generic(&mut h);
    press(&mut h, "Load into Project");
    assert_eq!(seen(&h, &name), placing(&name, &first, &project_view, None, 1), "the project comes forward, placing {name}");
}

/// A new adaptive family loaded, as in Revit: the project's last view comes forward, and the Component tool waits for the
/// family's four placement points, clicked in number order.
#[test]
fn load_into_project_of_a_new_adaptive_family_brings_the_projects_last_view_forward_placing_it_point_by_point() {
    let (mut h, project_view) = project();
    let (name, first) = new_generic(&mut h);
    make_family_adaptive(&mut h);
    panel_drawn(&mut h);
    press(&mut h, "Load into Project");
    assert_eq!(seen(&h, &name), placing(&name, &first, &project_view, Some(4), 1), "the project comes forward, placing {name}");
}

/// Load into Project and Close of a new family: the same as Load into Project, and the family's document is gone.
#[test]
fn load_into_project_and_close_of_a_new_family_closes_its_document_and_places_its_type() {
    let (mut h, project_view) = project();
    let (name, first) = new_generic(&mut h);
    press(&mut h, "Load into Project and Close");
    assert_eq!(seen(&h, &name), placing(&name, &first, &project_view, None, 0), "the document closes, placing {name}");
}

/// Load into Project and Close of a new adaptive family: the same as Load into Project, and the family's document is gone.
#[test]
fn load_into_project_and_close_of_a_new_adaptive_family_closes_its_document_and_places_it_point_by_point() {
    let (mut h, project_view) = project();
    let (name, first) = new_generic(&mut h);
    make_family_adaptive(&mut h);
    panel_drawn(&mut h);
    press(&mut h, "Load into Project and Close");
    assert_eq!(seen(&h, &name), placing(&name, &first, &project_view, Some(4), 0), "the document closes, placing {name}");
}

/// Family2 made with Family1's document in front, as the report's two families were: Load into Project and Close brings the
/// project forward placing Family2, as Revit's goes back to the project it loaded into, not to Family1's document, which stays
/// open behind it.
#[test]
fn load_into_project_and_close_of_a_family_made_over_another_document_brings_the_project_forward_placing_it() {
    let (mut h, project_view) = project();
    let (other, _) = new_generic(&mut h);
    let (name, first) = new_generic(&mut h);
    assert_ne!(name, other, "two documents, the second made over the first");
    press(&mut h, "Load into Project and Close");
    assert_eq!(seen(&h, &name), placing(&name, &first, &project_view, None, 1), "the project comes forward, placing {name}");
}

/// The families and types of what the project has placed.
fn placed(h: &Harness<BimApp>) -> Vec<(String, String)> {
    let m = &h.state().session.model;
    m.elements.values().filter_map(|e| e.family().map(|(f, t)| (f.to_string(), t.to_string()))).collect()
}

/// The placement a new family's load starts is the Component tool's own: a click in the project's plan places its type there.
#[test]
fn the_placement_a_new_familys_load_starts_places_it_with_a_click_in_the_plan() {
    let (mut h, _) = project();
    let (name, first) = new_generic(&mut h);
    press(&mut h, "Load into Project and Close");
    assert!(placed(&h).is_empty(), "nothing placed by the load itself");
    click(&mut h, P2(2000.0, 1000.0));
    assert_eq!(placed(&h), [(name, first)], "{}", h.state().status.text);
}

/// A new door's family loaded, as in Revit: the project comes forward with Modify | Place Door holding the family's type, since
/// a door stands in a wall, and a click on a wall places it there.
#[test]
fn load_into_project_of_a_new_door_family_places_it_with_place_door_in_a_wall() {
    let mut h = app(BOX);
    h.set_size(vec2(1800., 1000.));
    h.run();
    let project_view = front(&h);
    new_family_of(&mut h, "Door");
    let ed = h.state().active_family().expect("New Family opens the door's document");
    let name = ed.title().to_string();
    let first = ed.draft_family().ok().and_then(|f| f.types.keys().next().cloned()).expect("a new door has a type");
    press(&mut h, "Load into Project and Close");
    assert_eq!((front(&h), h.state().tool.clone(), h.state().families.len()), (project_view, Tool::Door, 0));
    assert!(h.query_all_by_label("Modify | Place Door").next().is_some(), "the contextual tab says so");
    assert_eq!(h.state().opening_pick("door"), (Some(name.clone()), Some(first.clone())));
    click(&mut h, P2(4000.0, 0.0));
    assert_eq!(placed(&h), [(name, first)], "{}", h.state().status.text);
}

/// The start page's New Family loads into the blank project behind it, which comes forward the same way.
#[test]
fn load_into_project_and_close_of_a_family_from_the_start_page_shows_the_blank_project_placing_it() {
    let (mut h, project_view) = project();
    from_the_start_page(&mut h);
    let ed = h.state().active_family().expect("the family's document");
    let (name, first) = (ed.title().to_string(), ed.draft_family().unwrap().types.keys().next().cloned().unwrap());
    press(&mut h, "Load into Project and Close");
    assert!(!h.state().home.shown, "the project, not the start page");
    assert_eq!(seen(&h, &name), placing(&name, &first, &project_view, None, 0));
}

/// A family no click places in the project's view in front (an annotation in the 3D view, a model's family on a schedule): the
/// project comes forward all the same with no tool in hand, and the Project Browser, opened if it was closed, shows it.
#[test]
fn a_family_no_click_places_in_the_projects_view_is_shown_in_the_project_browser() {
    use crate::dock::Palette;
    let schedule = Sheet::Schedule(bimcraft_core::schedule::VIEWS[0].0);
    for (kind, view, button) in [
        ("Generic Annotation", Sheet::View3D, "Load into Project"),
        ("Generic Annotation", Sheet::View3D, "Load into Project and Close"),
        ("Generic", schedule, "Load into Project"),
    ] {
        let (mut h, _) = project();
        h.state_mut().open_sheet(view);
        h.state_mut().show_palette(Palette::Browser, false);
        h.run();
        let project_view = front(&h);
        new_family_of(&mut h, kind);
        let name = h.state().active_family().expect("the family's document").title().to_string();
        press(&mut h, button);
        let documents = usize::from(button == "Load into Project");
        let want = Seen {
            in_project: true,
            front: project_view,
            tool: Tool::Modify,
            component: None,
            adaptive_points: None,
            place_component_tab: false,
            documents,
        };
        assert_eq!(seen(&h, &name), want, "{kind}, {button}");
        assert!(h.state().docking.shown(Palette::Browser), "{kind}: the Project Browser is open");
        assert_eq!(h.state().browser_reveal.as_deref(), Some(name.as_str()));
        // The document's tab reads the name too: the browser's row is the one in its palette.
        let browser = h.state().browser_rect;
        assert!(h.query_all_by_label(&name).any(|n| browser.contains(n.rect().center())), "{kind}: {name} is listed, in sight");
    }
}

/// How wide instance `id` is in plan, to the millimetre: what its family's type makes of it.
fn width(h: &Harness<BimApp>, id: Id) -> f64 {
    let m = &h.state().session.model;
    let Some(Element::Component(c)) = m.elements.get(id) else { return f64::NAN };
    let xs: Vec<f64> = m.component_pieces(c).iter().flat_map(|p| p.outline.iter().map(|q| q.0)).collect();
    let (lo, hi) = xs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| (lo.min(*x), hi.max(*x)));
    (hi - lo).round()
}

/// A family the project has, changed in its document and overwritten through Family Already Exists, as in Revit: the
/// project's last view comes forward with its instance updated, and no placement starts.
#[test]
fn a_changed_family_overwritten_brings_the_projects_last_view_forward_with_its_instance_updated_and_places_nothing() {
    let (mut h, project_view) = project();
    // Reload: Width 100 by default and 150 in its type A; an instance of A.
    let made = h.state_mut().run(
        "family",
        json!({"name":"Reload","parameters":[{"name":"Width","kind":"length","value":100}],"types":{"A":{"Width":150}},
               "forms":[{"profile":[[0,0],["Width",0],["Width",20],[0,20]],"to":50}]}),
    );
    assert!(made.is_some(), "{}", h.state().status.text);
    let placed = h.state_mut().run("component", json!({"family":"Reload","type":"A","at":[2000,2000]}));
    assert!(placed.is_some(), "{}", h.state().status.text);
    h.run();
    let id = find(&h, |e| matches!(e, Element::Component(c) if c.family == "Reload"));
    assert_eq!(width(&h, id), 150., "type A is 150 wide");
    // Opened in its document from the project's view, type A's Width made 200 in Family Types.
    h.state_mut().edit_family("Reload");
    h.run();
    press(&mut h, "Family Types");
    type_into(&mut h, "Parameter Value Width", "200");
    press(&mut h, "OK");
    let (tool, component) = (h.state().tool.clone(), h.state().component.clone());
    press(&mut h, "Load into Project");
    assert!(h.query_by_label(EXISTS).is_some(), "the project has Reload otherwise: Family Already Exists asks");
    press(&mut h, VALUES);
    let want =
        Seen { in_project: true, front: project_view, tool, component, adaptive_points: None, place_component_tab: false, documents: 1 };
    assert_eq!((seen(&h, "Reload"), width(&h, id)), (want, 200.), "the project comes forward, its instance 200 wide, nothing placed");
}

/// Where a label is drawn, as a user finds it.
#[derive(Debug, PartialEq)]
enum Place {
    /// Over the view: a message there, or the status's card in its corner.
    View,
    StatusBar,
    /// In the Properties palette, on screen.
    Properties,
    /// In the Properties palette, below its fold: the palette under it, or the status bar, covers it.
    BelowPropertiesFold,
    Elsewhere,
}

/// Where each label saying `part` is drawn.
fn said_at(h: &Harness<BimApp>, part: &str) -> Vec<(Place, egui::Rect)> {
    use crate::dock::Palette;
    let app = h.state();
    let screen = h.ctx.content_rect();
    // The status bar's row: where its Filter Selection funnel is, the lowest of the name.
    let row = h.query_all_by_label("Filter Selection").map(|n| n.rect()).max_by(|a, b| a.top().total_cmp(&b.top()));
    let (top, bottom) = row.map_or((screen.bottom() - 32., screen.bottom()), |r| (r.top() - 4., r.bottom() + 4.));
    let bar = egui::Rect::from_x_y_ranges(screen.x_range(), top..=bottom);
    // Properties' body: from its title down to the next palette's title under it, or the status bar.
    let titles: Vec<(Palette, egui::Rect)> = app.drop_headers.iter().map(|(p, r, _)| (*p, *r)).collect();
    let body = titles.iter().find(|(p, _)| *p == Palette::Properties).map(|(_, title)| {
        let foot = titles
            .iter()
            .filter(|(_, r)| r.top() >= title.bottom() && r.left() < title.right() && r.right() > title.left())
            .map(|(_, r)| r.top())
            .fold(top, f32::min);
        egui::Rect::from_x_y_ranges(title.x_range(), title.bottom()..=foot)
    });
    let column = body.map(|b| egui::Rect::from_x_y_ranges(b.x_range(), b.top()..=screen.bottom() + 10_000.));
    let place = |r: &egui::Rect| {
        let c = r.center();
        if app.view_rect.contains(c) {
            Place::View
        } else if bar.contains(c) {
            Place::StatusBar
        } else if body.is_some_and(|b| b.contains(c)) {
            Place::Properties
        } else if column.is_some_and(|b| b.contains(c)) {
            Place::BelowPropertiesFold
        } else {
            Place::Elsewhere
        }
    };
    h.query_all_by_label_contains(part).map(|n| n.rect()).map(|r| (place(&r), r)).collect()
}

/// Says why a load was refused where the eye is, over the view or in the status bar: the refusal's text, `part` of it. It is
/// said once, in the document's card over its view, as for a family that isn't adaptive, and stays while the view is drawn
/// again.
#[track_caller]
fn refusal_seen(h: &mut Harness<BimApp>, part: &str) {
    let at = said_at(h, part);
    assert!(
        at.iter().any(|(p, _)| matches!(p, Place::View | Place::StatusBar)),
        "why it wasn't loaded, over the view or in the status bar: said at {at:?}; the view {:?}; the status {:?}; the refusal {:?}",
        h.state().view_rect,
        h.state().status.text,
        h.state().active_family().and_then(|ed| ed.problem().map(str::to_string)),
    );
    assert_eq!(at.len(), 1, "said once: {at:?}");
    for _ in 0..3 {
        h.run();
    }
    let at = said_at(h, part);
    assert!(matches!(at[..], [(Place::View, _)]), "still said over the view, drawn again: {at:?}");
}

/// A load of a new adaptive family the `family` command refuses (a formula naming a parameter the family hasn't) says why over
/// the view or in the status bar: an adaptive family's Properties end with it, below the palette's fold.
#[test]
fn a_refused_load_of_a_new_adaptive_family_says_why_over_the_view_or_in_the_status_bar() {
    let (mut h, _) = project();
    let (name, _) = new_generic(&mut h);
    make_family_adaptive(&mut h);
    h.state_mut().active_family_mut().expect("the family's document").set_formula("Width", "Nope + 1");
    h.run();
    press(&mut h, "Load into Project");
    assert!(!families(&h).contains(&name), "the `family` command refuses it");
    refusal_seen(&mut h, "Nope");
}

/// While a draw tool is in hand its Options Bar floats over the view's top left: the refusal stands clear of it, and comes back up
/// once the bar is gone.
#[test]
fn a_refused_load_says_why_clear_of_the_options_bar_of_the_tool_in_hand() {
    let (mut h, _) = project();
    new_generic(&mut h);
    make_family_adaptive(&mut h);
    let ed = h.state_mut().active_family_mut().expect("the family's document");
    // Long enough to run the view's whole width.
    ed.set_formula("Width", &format!("Nope_{} + 1", "long_".repeat(40)));
    ed.modeller.tool = crate::adaptive_view::Draw::Line(Vec::new());
    h.run();
    press(&mut h, "Load into Project");
    refusal_seen(&mut h, "Nope");
    let bar = h.state().options_rect;
    assert!(bar.is_positive(), "Line's options are up");
    let (_, said) = said_at(&h, "Nope").remove(0);
    assert!(!said.intersects(bar), "the refusal {said:?} under the Options Bar {bar:?}");
    let cube = crate::orbit::Orbit::cube_rect(h.state().active_family().expect("the family's document").modeller.rect);
    assert!(!said.intersects(cube), "the refusal {said:?} over the ViewCube {cube:?}");
    h.state_mut().active_family_mut().expect("the family's document").modeller.tool = crate::adaptive_view::Draw::Modify;
    h.run();
    assert!(!h.state().options_rect.is_positive(), "no options with Modify");
    let (_, up) = said_at(&h, "Nope").remove(0);
    assert!(up.top() < said.top(), "back under the tabs: {up:?}, it was at {said:?}");
}

/// A new adaptive family whose name was cleared in Properties isn't loaded, and says why over the view or in the status bar.
#[test]
fn a_new_adaptive_family_with_no_name_says_why_it_isnt_loaded_over_the_view_or_in_the_status_bar() {
    let (mut h, _) = project();
    new_generic(&mut h);
    make_family_adaptive(&mut h);
    let before = families(&h);
    h.get_by_label("Family name").focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.key_press(Key::Backspace);
    h.run();
    h.get_by_label("Close Family").focus();
    h.run();
    assert_eq!(h.state().active_family().map(|ed| ed.title().to_string()), Some(String::new()), "the name cleared");
    press(&mut h, "Load into Project");
    assert_eq!(families(&h), before, "nothing loaded");
    refusal_seen(&mut h, "needs a name");
}

fn generic(h: &mut Harness<BimApp>) {
    new_family_of(h, "Generic");
}

fn furniture(h: &mut Harness<BimApp>) {
    new_family_of(h, "Furniture");
}

fn door(h: &mut Harness<BimApp>) {
    new_family_of(h, "Door");
}

fn window(h: &mut Harness<BimApp>) {
    new_family_of(h, "Window");
}

fn annotation(h: &mut Harness<BimApp>) {
    new_family_of(h, "Generic Annotation");
}

fn adaptive(h: &mut Harness<BimApp>) {
    new_family_of(h, "Generic");
    make_family_adaptive(h);
}

fn adaptive_point(h: &mut Harness<BimApp>) {
    adaptive(h);
    tool(h, "Point");
    click_model(h, [500., 500., 0.], Modifiers::NONE);
    tool(h, "Modify");
}

fn adaptive_panel(h: &mut Harness<BimApp>) {
    adaptive(h);
    panel_drawn(h);
}

/// A ready-made adaptive panel from Manage's Adaptive Component panel.
fn ready_made(h: &mut Harness<BimApp>, label: &str) {
    new_family_of(h, "Generic");
    press(h, "Manage");
    press(h, label);
    assert!(h.state().active_family().is_some_and(|ed| ed.adaptive.is_some()), "{label}: the family is adaptive");
}

fn four_point_panel(h: &mut Harness<BimApp>) {
    ready_made(h, "Four-Point Panel");
}

fn six_point_panel(h: &mut Harness<BimApp>) {
    ready_made(h, "Six-Point Panel");
}

fn nine_point_panel(h: &mut Harness<BimApp>) {
    ready_made(h, "Nine-Point Panel");
}

fn framed_lofts(h: &mut Harness<BimApp>) {
    ready_made(h, "Framed Panel (Lofts)");
}

fn framed_sweep(h: &mut Harness<BimApp>) {
    ready_made(h, "Framed Panel (Sweep)");
}

/// Family1 loaded and left open, then Family2 made adaptive and modelled beside it, as the report's two families were.
fn second_adaptive(h: &mut Harness<BimApp>) {
    adaptive_panel(h);
    press(h, "Load into Project");
    adaptive_panel(h);
}

/// The start page's New Family with no project behind it, Furniture (the top of its list, which scrolls): Load into Project
/// loads into the blank project.
fn from_the_start_page(h: &mut Harness<BimApp>) {
    h.state_mut().show_start_page();
    h.run();
    press(h, "New Family");
    press(h, "Furniture");
}

fn adaptive_from_the_start_page(h: &mut Harness<BimApp>) {
    from_the_start_page(h);
    make_family_adaptive(h);
    panel_drawn(h);
}

/// Every kind of new family a user makes goes into the project on Load into Project, whatever its category, adaptive or not,
/// drawn by hand or ready-made: none of them is left out, said or not.
#[test]
fn every_kind_of_new_family_goes_into_the_project_on_load_into_project() {
    type Make = fn(&mut Harness<BimApp>);
    let kinds: [(&str, Make); 17] = [
        ("Generic", generic),
        ("Furniture", furniture),
        ("Door", door),
        ("Window", window),
        ("Generic Annotation", annotation),
        ("Generic, Make Family Adaptive", adaptive),
        ("Generic, Make Family Adaptive, a reference point", adaptive_point),
        ("Generic, Make Family Adaptive, four adaptive points, a closed line, its extrusion", adaptive_panel),
        ("Generic, Four-Point Panel", four_point_panel),
        ("Generic, Six-Point Panel", six_point_panel),
        ("Generic, Nine-Point Panel", nine_point_panel),
        ("Generic, Framed Panel (Lofts)", framed_lofts),
        ("Generic, Framed Panel (Sweep)", framed_sweep),
        ("a second adaptive family, the first loaded and still open", second_adaptive),
        ("Furniture, from the start page", from_the_start_page),
        (
            "Furniture, from the start page, Make Family Adaptive, four adaptive points, a closed line, its extrusion",
            adaptive_from_the_start_page,
        ),
        ("Generic, its name typed", |h| {
            new_family_of(h, "Generic");
            type_into(h, "Family name", "PALO");
            h.get_by_label("Close Family").focus();
            h.run();
        }),
    ];
    let mut left_out = Vec::new();
    for (what, make) in kinds {
        let (mut h, _) = project();
        make(&mut h);
        let name = h.state().active_family().map(|ed| ed.title().to_string()).unwrap_or_else(|| panic!("{what}: no family document"));
        press(&mut h, "Load into Project");
        let app = h.state();
        if !app.session.model.families.contains_key(&name) {
            let said = app.active_family().and_then(|ed| ed.problem().map(str::to_string));
            let status = Some(app.status.text.clone()).filter(|s| !s.is_empty());
            let asked = app.family_loading.is_some().then_some("a question waits");
            let why = said.or(status).or(asked.map(str::to_string)).unwrap_or_else(|| "nothing said".into());
            left_out.push(format!("{what} ({name}): {why}"));
        }
    }
    assert!(left_out.is_empty(), "new families Load into Project left out of the project:\n{}", left_out.join("\n"));
}

/// File > Save Family As…, answered with family file `name` in folder `dir`.
fn save_family_as(h: &mut Harness<BimApp>, dir: &std::path::Path, name: &str) {
    press(h, "File");
    h.get_by(|n| n.label().is_some_and(|l| l.starts_with("Save Family As"))).click();
    h.run();
    let file = dir.join(bimcraft_core::files::file_name(name, bimcraft_core::files::FAMILY));
    let tx = crate::dialog::BEGUN.with(|b| b.borrow_mut().pop()).expect("Save Family As asks where");
    tx.send(Some(vec![file.clone()])).unwrap();
    h.run();
    assert!(file.exists(), "the family saved to {}", file.display());
}

/// A new family saved as PALO takes the file's name, as Revit's family is named by its file: the document is PALO, and Load
/// into Project puts PALO into the project, not the Family1 the app first called it.
#[test]
fn a_new_family_saved_as_a_file_takes_its_name_and_loads_under_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = project();
    let (name, _) = new_generic(&mut h);
    save_family_as(&mut h, dir.path(), "PALO");
    press(&mut h, "Load into Project");
    // The project came forward; the document is open behind it.
    let document = h.state().families.iter().find_map(|d| d.ed.as_ref()).map(|ed| ed.title().to_string());
    let (title, list) = (document, families(&h));
    assert_eq!(
        (title.as_deref(), list.contains(&"PALO".to_string()), list.contains(&name)),
        (Some("PALO"), true, false),
        "the document and the project's family are named PALO, after the file; the project's families: {list:?}",
    );
}

/// The project's family `name`, as it is defined.
fn defined(h: &Harness<BimApp>, name: &str) -> Option<Value> {
    h.state().session.model.families.get(name).and_then(|f| serde_json::to_value(f).ok())
}

/// A family of the project's saved under another name is another family, as Revit's Save As makes it: Load into Project
/// loads it beside the project's, which stays as it was, and places it as any family the project hadn't.
#[test]
fn a_projects_family_saved_as_another_file_is_another_family_and_loads_beside_the_projects() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, project_view) = project();
    let made = h.state_mut().run(
        "family",
        json!({"name":"Reload","parameters":[{"name":"Width","kind":"length","value":100}],"types":{"A":{"Width":150}},
               "forms":[{"profile":[[0,0],["Width",0],["Width",20],[0,20]],"to":50}]}),
    );
    assert!(made.is_some(), "{}", h.state().status.text);
    h.run();
    let was = defined(&h, "Reload");
    h.state_mut().edit_family("Reload");
    h.run();
    save_family_as(&mut h, dir.path(), "Reload 2");
    assert_eq!(h.state().active_family().map(|ed| ed.title().to_string()).as_deref(), Some("Reload 2"), "named by its file");
    press(&mut h, "Load into Project");
    assert_eq!(seen(&h, "Reload 2"), placing("Reload 2", "A", &project_view, None, 1), "{}", h.state().status.text);
    assert_eq!(defined(&h, "Reload"), was, "the project's Reload is as it was, under its name");
}

/// PALO in the project, with two types and a symbolic line the families saved under its name here haven't.
fn project_with_palo(h: &mut Harness<BimApp>) -> Value {
    let made = h.state_mut().run(
        "family",
        json!({"name":"PALO","parameters":[{"name":"Width","kind":"length","value":100}],"types":{"A":{"Width":150},"B":{"Width":300}},
               "forms":[{"profile":[[0,0],["Width",0],["Width",20],[0,20]],"to":50}],
               "symbols":[{"line":[[0,0],[100,100]]}]}),
    );
    assert!(made.is_some(), "{}", h.state().status.text);
    h.run();
    let palo = defined(h, "PALO").expect("the project's PALO");
    assert_eq!(palo["symbols"].as_array().map(Vec::len), Some(1), "PALO has its symbolic line: {palo}");
    palo
}

/// The family file `name` in `dir` holds: its name, its types' names, and how many forms and symbols it has.
fn held(dir: &std::path::Path, name: &str) -> (String, Vec<String>, usize, usize) {
    let file = dir.join(bimcraft_core::files::file_name(name, bimcraft_core::files::FAMILY));
    let v: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let count = |k: &str| v[k].as_array().map_or(0, Vec::len);
    let types = v["types"].as_object().map(|t| t.keys().cloned().collect()).unwrap_or_default();
    (v["name"].as_str().unwrap_or_default().to_string(), types, count("forms"), count("symbols"))
}

/// A new family saved under the name of one the project has: the file holds the document's family alone, on Save As, on every
/// Save after it and in the Favorites; the project's is as it was; and Load into Project asks, as for any family it has.
#[test]
fn a_new_family_saved_under_a_name_the_project_has_is_saved_whole_and_leaves_the_projects_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = project();
    h.state_mut().favorites_path = Some(dir.path().join("favorites.json"));
    let palo = project_with_palo(&mut h);
    let (_, first) = new_generic(&mut h);
    let forms = h.state().active_family().unwrap().draft_family().unwrap().forms.len();
    let want = ("PALO".to_string(), vec![first.clone()], forms, 0);
    save_family_as(&mut h, dir.path(), "PALO");
    assert_eq!(held(dir.path(), "PALO"), want, "Save As: the document's family");
    // Edited and saved to the same file.
    h.state_mut().active_family_mut().unwrap().set_formula("Width", "Depth + 1");
    h.run();
    assert!(h.state().active_family().unwrap().unsaved(), "an edit to save");
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    let ed = h.state().active_family().unwrap();
    assert!(!ed.unsaved(), "saved: {:?}, {}", ed.problem(), h.state().status.text);
    assert_eq!(held(dir.path(), "PALO"), want, "Save: the document's family, nothing of the project's");
    let text = std::fs::read_to_string(dir.path().join(bimcraft_core::files::file_name("PALO", bimcraft_core::files::FAMILY))).unwrap();
    assert!(text.contains("Depth + 1"), "with the edit");
    // Add to Favorites keeps the same family.
    h.state_mut().active_family_mut().unwrap().ask.favorite = true;
    h.run();
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(dir.path().join("favorites.json")).unwrap()).unwrap();
    let kept = &kept["families"]["PALO"]["family"];
    let types: Vec<String> = kept["types"].as_object().expect("PALO in the Favorites").keys().cloned().collect();
    assert_eq!((types, kept["symbols"].as_array().map_or(0, Vec::len)), (vec![first], 0), "the Favorites' too");
    assert_eq!(defined(&h, "PALO"), Some(palo.clone()), "the project's PALO is as it was");
    press(&mut h, "Load into Project");
    assert!(h.query_by_label(EXISTS).is_some(), "the project has PALO otherwise: Family Already Exists asks");
    assert_eq!(defined(&h, "PALO"), Some(palo), "and nothing is loaded before the answer");
}

/// A family of the project's saved under the name of another it has: the file holds the document's, and neither changes.
#[test]
fn a_projects_family_saved_under_the_name_of_another_leaves_both_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = project();
    let palo = project_with_palo(&mut h);
    let made = h.state_mut().run(
        "family",
        json!({"name":"Reload","parameters":[{"name":"Width","kind":"length","value":100}],"types":{"R":{}},
        "forms":[{"profile":[[0,0],["Width",0],["Width",20]],"to":50}]}),
    );
    assert!(made.is_some(), "{}", h.state().status.text);
    let reload = defined(&h, "Reload");
    h.state_mut().edit_family("Reload");
    h.run();
    let want = ("PALO".to_string(), vec!["R".to_string()], 1, 0);
    save_family_as(&mut h, dir.path(), "PALO");
    assert_eq!(held(dir.path(), "PALO"), want);
    h.state_mut().active_family_mut().unwrap().set_formula("Width", "60 + 60");
    h.run();
    assert!(h.state().active_family().unwrap().unsaved(), "an edit to save");
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    assert!(!h.state().active_family().unwrap().unsaved(), "saved");
    assert_eq!(held(dir.path(), "PALO"), want, "saved again: the document's alone");
    assert_eq!((defined(&h, "PALO"), defined(&h, "Reload")), (Some(palo), reload), "the project's two are as they were");
    press(&mut h, "Load into Project");
    assert!(h.query_by_label(EXISTS).is_some(), "Family Already Exists asks about PALO");
}

/// An adaptive family saved as PALO, then its name cleared and Ctrl+S pressed: refused, and said over the view.
fn save_refused(h: &mut Harness<BimApp>, dir: &std::path::Path) {
    new_generic(h);
    make_family_adaptive(h);
    save_family_as(h, dir, "PALO");
    h.get_by_label("Family name").focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.key_press(Key::Backspace);
    h.run();
    h.get_by_label("Close Family").focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    refusal_seen(h, "needs a name");
}

/// Why an adaptive family wasn't saved goes once the draft is mended, as why it wasn't loaded does.
#[test]
fn a_refused_save_of_an_adaptive_family_is_said_until_the_draft_is_mended() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = project();
    save_refused(&mut h, dir.path());
    type_into(&mut h, "Family name", "PALO 2");
    h.get_by_label("Close Family").focus();
    h.run();
    assert_eq!(said_at(&h, "needs a name"), [], "mended: no longer said");
}

/// Mended and saved with the name's field still typed in: the save going in takes away what the last one was refused for.
#[test]
fn a_save_that_goes_in_takes_away_why_the_last_was_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = project();
    save_refused(&mut h, dir.path());
    type_into(&mut h, "Family name", "PALO 2");
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    assert_eq!(held(dir.path(), "PALO").0, "PALO 2", "saved");
    assert_eq!(said_at(&h, "needs a name"), [], "no longer said");
}

/// Undo of the load whose family is being placed: the family goes, and its placement ends with it, rather than going on with
/// another family nobody chose.
#[test]
fn undoing_the_load_of_the_family_being_placed_ends_its_placement() {
    for (kind, tool, at) in [("Generic", Tool::Component, P2(2000.0, 1000.0)), ("Door", Tool::Door, P2(4000.0, 0.0))] {
        let mut h = app(BOX);
        h.set_size(vec2(1800., 1000.));
        h.run();
        new_family_of(&mut h, kind);
        let name = h.state().active_family().expect("the family's document").title().to_string();
        press(&mut h, "Load into Project and Close");
        assert_eq!(h.state().tool, tool, "{kind}: being placed");
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run();
        assert!(!families(&h).contains(&name), "{kind}: the load undone");
        assert_eq!(h.state().tool, Tool::Modify, "{kind}: its placement ended");
        click(&mut h, at);
        assert_eq!(placed(&h), [], "{kind}: a click places nothing");
    }
}

/// Undo of anything else leaves the placement going: the last instance placed goes, its family stays in hand.
#[test]
fn undoing_an_instance_leaves_its_family_being_placed() {
    let (mut h, _) = project();
    let (name, first) = new_generic(&mut h);
    press(&mut h, "Load into Project and Close");
    click(&mut h, P2(2000.0, 1000.0));
    assert_eq!(placed(&h).len(), 1, "{}", h.state().status.text);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!((placed(&h), h.state().tool.clone(), h.state().placing()), (vec![], Tool::Component, Some((name, first))));
}

/// Renamed in the document first and then saved under that name, it is another family all the same: the project's stays.
#[test]
fn a_projects_family_renamed_then_saved_under_that_name_leaves_the_projects_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = project();
    let made =
        h.state_mut().run("family", json!({"name":"Reload","types":{"A":{}},"forms":[{"profile":[[0,0],[100,0],[100,20]],"to":50}]}));
    assert!(made.is_some(), "{}", h.state().status.text);
    let was = defined(&h, "Reload");
    h.state_mut().edit_family("Reload");
    h.run();
    type_into(&mut h, "Family name", "Reload 2");
    h.get_by_label("Close Family").focus();
    h.run();
    save_family_as(&mut h, dir.path(), "Reload 2");
    assert!(!h.state().active_family().unwrap().unsaved(), "saved");
    press(&mut h, "Load into Project");
    assert!(defined(&h, "Reload 2").is_some(), "{}", h.state().status.text);
    assert_eq!(defined(&h, "Reload"), was, "the project's Reload is as it was");
}

/// File > New with a changed family's document open asks about it first. Load into Project and Close there loads it and
/// closes the document on the way out of the project: nothing is placed in the project being left, whose own question follows.
#[test]
fn load_into_project_and_close_on_the_way_out_of_the_project_loads_and_places_nothing() {
    let (mut h, _) = project();
    new_generic(&mut h);
    type_into(&mut h, "Family name", "Leaving");
    key(&mut h, Key::Enter);
    // From the project's tab, where its keys work.
    let tab = h.state().tab_rects.iter().find(|(s, _)| !matches!(s, Sheet::Family(..))).map(|(_, r)| r.center());
    click_at(&mut h, tab.expect("the project's tab"));
    assert!(h.state().active_family().is_none(), "the project's view in front");
    h.key_press_modifiers(Modifiers::COMMAND, Key::N);
    h.run();
    empty_project(&mut h);
    assert!(h.query_by_label("Save changes to Leaving?").is_some(), "the document is asked about first");
    press_near(&mut h, "Load into Project and Close", "Close Without Loading");
    let app = h.state();
    assert!(app.session.model.families.contains_key("Leaving"), "loaded: {}", app.status.text);
    assert_eq!((app.families.len(), app.tool.clone(), app.component.clone()), (0, Tool::Modify, None), "closed, nothing placed");
    assert!(h.query_by_label(&format!("Save changes to {}?", app.session.model.name)).is_some(), "then the project's question");
}

/// Save As, Save and Add to Favorites of a new family all write it, whatever the project's materials are drawn with.
fn saved_everywhere(h: &mut Harness<BimApp>, what: &str) {
    let dir = tempfile::tempdir().unwrap();
    h.state_mut().favorites_path = Some(dir.path().join("favorites.json"));
    let (_, first) = new_generic(h);
    let said = |h: &Harness<BimApp>| h.state().active_family().and_then(|ed| ed.problem().map(str::to_string));
    let drawn = said(h);
    press(h, "File");
    h.get_by(|n| n.label().is_some_and(|l| l.starts_with("Save Family As"))).click();
    h.run();
    let tx = crate::dialog::BEGUN.with(|b| b.borrow_mut().pop());
    assert!(tx.is_some(), "{what}: Save Family As asks where; said instead: {:?}", said(h));
    tx.unwrap().send(Some(vec![dir.path().join(bimcraft_core::files::file_name("PALO", bimcraft_core::files::FAMILY))])).unwrap();
    h.run();
    assert_eq!(held(dir.path(), "PALO"), ("PALO".to_string(), vec![first], 1, 0), "{what}: Save As");
    h.state_mut().active_family_mut().unwrap().set_formula("Width", "Depth + 1");
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    assert_eq!((said(h), h.state().active_family().unwrap().unsaved()), (None, false), "{what}: Save");
    h.state_mut().active_family_mut().unwrap().ask.favorite = true;
    h.run();
    assert_eq!(said(h), None, "{what}: Add to Favorites");
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(dir.path().join("favorites.json")).unwrap()).unwrap();
    assert!(kept["families"]["PALO"].is_object(), "{what}: kept: {kept}");
    assert_eq!(drawn, None, "{what}: and it was drawn when made");
}

/// A material of the project's drawn with a fill pattern of the project's own, which the family doesn't use, keeps no family
/// from being saved or drawn.
#[test]
fn a_new_family_is_saved_in_a_project_whose_materials_name_a_fill_pattern_of_its_own() {
    let mut h = app(r#"fill_pattern {"name": "My Hatch", "lines": [{"angle": 30, "spacing": 4}]}
material {"name": "Ballast", "cut": "My Hatch", "surface": "My Hatch"}"#);
    h.set_size(vec2(1800., 1000.));
    h.run();
    saved_everywhere(&mut h, "a pattern of its own");
}

/// Nor does a project in another language, whose fill patterns have other names than the English ones.
#[test]
fn a_new_family_is_saved_in_a_project_in_another_language() {
    let mut h = app(r#"new {"language": "pt"}
material {"name": "Lastro", "cut": "Areia"}"#);
    h.set_size(vec2(1800., 1000.));
    h.run();
    saved_everywhere(&mut h, "a project in Portuguese");
}

/// A project with a Handle with a symbolic line, and a Cabinet that nests one alike and places it.
const NESTING: &str = r#"family {"name": "Handle", "category": "generic", "types": {"H": {}}, "forms": [{"profile": [[0, 0], [40, 0], [40, 20]], "to": 30}], "symbols": [{"line": [[0, 0], [100, 100]]}]}
family {"name": "Cabinet", "category": "furniture", "types": {"C": {}}, "forms": [{"profile": [[0, 0], [600, 0], [600, 400]], "to": 800}]}
family {"name": "Cabinet", "nest": {"name": "Handle", "definition": {"category": "generic", "types": {"H": {}}, "forms": [{"profile": [[0, 0], [40, 0], [40, 20]], "to": 30}], "symbols": [{"line": [[0, 0], [100, 100]]}]}}}
family {"name": "Cabinet", "nested_instance": {"family": "Handle", "type": "H", "at": [100, 50]}}"#;

/// A nested family's document is not the project's family of the same name: what was deleted in it isn't saved with it, and
/// the project's stays as it was.
#[test]
fn a_nested_familys_document_is_saved_without_what_the_projects_family_of_its_name_has() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = app(NESTING);
    h.set_size(vec2(1800., 1000.));
    h.run();
    let was = defined(&h, "Handle");
    h.state_mut().edit_family("Cabinet");
    h.run();
    h.state_mut().active_family_mut().unwrap().open_nested = Some("Handle".into());
    h.run();
    let ed = h.state_mut().active_family_mut().unwrap();
    assert!(ed.into_host && ed.title() == "Handle", "the nested Handle's own document");
    ed.remove_symbol(0);
    h.run();
    save_family_as(&mut h, dir.path(), "Handle");
    assert_eq!(held(dir.path(), "Handle"), ("Handle".to_string(), vec!["H".to_string()], 1, 0), "without the line deleted");
    // Saved under another name, it renames nothing, and is saved as it stands.
    save_family_as(&mut h, dir.path(), "Knob");
    assert_eq!(held(dir.path(), "Knob"), ("Knob".to_string(), vec!["H".to_string()], 1, 0));
    assert_eq!(defined(&h, "Handle"), was, "the project's Handle is as it was");
}

/// The last symbolic line, or the last nested family, deleted in the document of a family of the project's isn't saved with it.
#[test]
fn the_last_part_deleted_from_a_projects_family_is_not_saved_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = app(NESTING);
    h.set_size(vec2(1800., 1000.));
    h.run();
    h.state_mut().edit_family("Handle");
    h.run();
    h.state_mut().active_family_mut().unwrap().remove_symbol(0);
    h.run();
    save_family_as(&mut h, dir.path(), "Handle");
    assert_eq!(held(dir.path(), "Handle"), ("Handle".to_string(), vec!["H".to_string()], 1, 0), "without the line deleted");
    h.state_mut().edit_family("Cabinet");
    h.run();
    let ed = h.state_mut().active_family_mut().unwrap();
    assert_eq!((ed.nested.len(), ed.nested_instances.len()), (1, 1));
    ed.nested_instances.clear();
    ed.nested.clear();
    h.run();
    save_family_as(&mut h, dir.path(), "Cabinet");
    let file = dir.path().join(bimcraft_core::files::file_name("Cabinet", bimcraft_core::files::FAMILY));
    let v: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    assert_eq!((v.get("nested"), v.get("nested_instances")), (None, None), "nothing nested any more");
    let project = &h.state().session.model.families;
    assert_eq!((project["Handle"].symbols.len(), project["Cabinet"].nested.len()), (1, 1), "the project's are as they were");
}

/// Refused with the name's field still typed in, a save says why until the name is mended: only leaving the field mends nothing.
#[test]
fn a_refusal_stays_when_the_field_is_only_left() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = project();
    new_generic(&mut h);
    make_family_adaptive(&mut h);
    save_family_as(&mut h, dir.path(), "PALO");
    h.get_by_label("Family name").focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.key_press(Key::Backspace);
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    refusal_seen(&mut h, "needs a name");
    h.get_by_label("Close Family").focus();
    h.run();
    refusal_seen(&mut h, "needs a name");
    type_into(&mut h, "Family name", "PALO 2");
    assert_eq!(said_at(&h, "needs a name"), [], "mended, the field still typed in");
}

/// What was refused for a formula goes as soon as the formula is mended in Family Types, not when the dialog closes.
#[test]
fn a_refusal_goes_once_its_cause_is_mended_in_a_dialog_still_open() {
    let (mut h, _) = project();
    new_generic(&mut h);
    make_family_adaptive(&mut h);
    h.state_mut().active_family_mut().unwrap().set_formula("Width", "Nope + 1");
    h.run();
    press(&mut h, "Load into Project");
    press(&mut h, "Create");
    press(&mut h, "Family Types");
    let said = |h: &Harness<BimApp>| h.state().active_family().and_then(|ed| ed.problem().map(str::to_string));
    assert!(said(&h).is_some_and(|p| p.contains("Nope")), "{:?}", said(&h));
    h.state_mut().active_family_mut().unwrap().set_formula("Width", "");
    h.run();
    assert!(h.state().active_family().unwrap().modal(), "Family Types is still open");
    assert_eq!(said(&h), None, "mended: no longer said");
}

/// Undo of a type's rename while it is being placed: the type is there under the name it had, and its placement goes on.
#[test]
fn undoing_the_rename_of_the_type_being_placed_leaves_it_being_placed() {
    let (mut h, _) = project();
    let (name, first) = new_generic(&mut h);
    press(&mut h, "Load into Project and Close");
    assert_eq!(h.state().placing(), Some((name.clone(), first.clone())));
    // Renamed in the Project Browser, its row in sight.
    type_into(&mut h, "Search the Project Browser", &name);
    let row = crate::browser::Ren::Type { category: None, family: Some(name.clone()), name: first.clone() };
    h.state_mut().begin_browser_rename(Some(row));
    h.run();
    type_into(&mut h, "New name", "Renamed");
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(h.state().placing(), Some((name.clone(), "Renamed".to_string())), "the tool follows the rename: {}", h.state().status.text);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert!(h.state().session.model.families[&name].types.contains_key(&first), "the rename undone");
    assert_eq!((h.state().tool.clone(), h.state().placing()), (Tool::Component, Some((name, first))), "still being placed");
}
