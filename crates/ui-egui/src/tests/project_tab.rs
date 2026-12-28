//! Ordinary overlapping project instances can each be preselected in a model view.
use super::*;

const BOXES: &str = r#"family {"name":"Front Box","category":"generic","types":{"Standard":{}},"forms":[{"profile":[[0,0],[600,0],[600,400],[0,400]],"to":800}]}
family {"name":"Rear Box","category":"generic","types":{"Standard":{}},"forms":[{"profile":[[0,0],[600,0],[600,400],[0,400]],"to":800}]}
component {"family":"Front Box","type":"Standard","at":[5000,0]}"#;

fn other_after_tab(h: &mut Harness<BimApp>, at: Pos2, view: &str) {
    let boxes =
        h.state().session.model.elements.iter().filter_map(|(id, e)| matches!(e, Element::Component(_)).then_some(*id)).collect::<Vec<_>>();
    assert_eq!(boxes.len(), 2);
    click_at(h, at);
    assert_eq!(h.state().selection.len(), 1, "{view} has an ordinary first pick");
    let first = h.state().selection[0];
    if view != "3d" {
        assert_eq!(first, find(h, |e| matches!(e, Element::Component(c) if c.family == "Front Box")), "the nearer instance comes first");
    }
    assert!(boxes.contains(&first), "{view} clicked {first}");
    let other = *boxes.iter().find(|id| **id != first).unwrap();
    h.hover_at(at);
    h.run();
    key(h, Key::Tab);
    h.run();
    assert_eq!(h.state().nested_tab.current(), Some(other), "the candidate is preselected before the click");
    let model = &h.state().session.model;
    let Some(Element::Component(component)) = model.elements.get(other) else { panic!("expected a placed component") };
    let label = format!("{} · {} / {}", crate::canvas::named(model, other), component.family, component.type_name);
    assert!(h.query_by_label(label.as_str()).is_some(), "the status bar names the candidate");
    if let Some(dir) = std::env::var_os("BIMCRAFT_PROJECT_TAB_CAPTURE") {
        for (name, theme, light_canvas) in
            [("light", egui::Theme::Light, false), ("dark", egui::Theme::Dark, false), ("dark-light", egui::Theme::Dark, true)]
        {
            h.ctx.set_theme(theme);
            h.state_mut().light_canvas = light_canvas;
            h.run();
            h.run();
            assert_eq!(h.state().nested_tab.current(), Some(other));
            assert!(h.query_by_label(label.as_str()).is_some());
            h.render().unwrap().save(std::path::Path::new(&dir).join(format!("tab-{view}-{name}.png"))).unwrap();
        }
    }
    click_at(h, at);
    assert_eq!(h.state().selection, [other], "Tab and click take the second projected owner in {view}");
    key(h, Key::Tab);
    click_at(h, at);
    assert_eq!(h.state().selection, [first], "cycling wraps to the ordinary first pick in {view}");
    key(h, Key::Tab);
    h.hover_at(at + vec2(12., 0.));
    h.run();
    h.hover_at(at);
    h.run();
    assert_eq!(h.state().nested_tab.current(), Some(first), "moving the pointer starts the cycle again");
}

#[test]
fn tab_reaches_a_second_overlapping_project_instance_in_3d() {
    let mut h = app(&format!("{BOXES}\n{}", r#"component {"family":"Rear Box","type":"Standard","at":[5000,0]}"#));
    press(&mut h, "Default 3D View");
    h.run();
    let at = h.state().screen3([5300.0, 200.0, 400.0]);
    other_after_tab(&mut h, at, "3d");
}

#[test]
fn tab_follows_the_rear_face_of_a_section_box_during_a_drag() {
    let mut h = app(&format!("{BOXES}\n{}", r#"component {"family":"Rear Box","type":"Standard","at":[5000,700]}"#));
    h.state_mut().run("section_box", json!({"min":[4800,-200,-200],"max":[5800,1150,1100]}));
    h.state_mut().cut_fills_3d = false;
    press(&mut h, "Default 3D View");
    let cam = h.state().orbit.camera.unwrap();
    h.state_mut().orbit.camera =
        Some(bimcraft_core::view3d::Camera { azimuth: -90., elevation: 16., target: [5300., 450., 450.], scale: 0.3, lens: None, ..cam });
    h.run();
    let front = find(&h, |e| matches!(e, Element::Component(c) if c.family == "Front Box"));
    let rear = find(&h, |e| matches!(e, Element::Component(c) if c.family == "Rear Box"));
    let back = |h: &Harness<BimApp>| {
        let m = &h.state().session.model;
        m.default_3d().and_then(|id| m.section_box(id)).unwrap().1[1]
    };
    for (to, expected) in [(550., front), (1150., rear)] {
        let before = back(&h);
        let a = h.state().screen3([5300., before, 450.]);
        let b = h.state().screen3([5300., to, 450.]);
        h.hover_at(a);
        h.run();
        h.event(Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.run();
        for ratio in [0.5, 1.0] {
            h.hover_at(a + (b - a) * ratio);
            h.run();
        }
        h.run();
        assert_eq!(back(&h), before, "the dragged face has not been written to the model");
        assert_eq!(h.state().nested_tab.current(), Some(front), "the front item remains under the pointer");
        key(&mut h, Key::Tab);
        assert_eq!(h.state().nested_tab.current(), Some(expected), "Tab while dragging the back face from {before} to {to}");
        if let Some(dir) = std::env::var_os("BIMCRAFT_PROJECT_TAB_CAPTURE") {
            let phase = if expected == front { "shrink" } else { "expand" };
            h.render().unwrap().save(std::path::Path::new(&dir).join(format!("tab-box-preview-{phase}.png"))).unwrap();
        }
        h.event(Event::PointerButton { pos: b, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        h.run();
        assert!((back(&h) - to).abs() < 20.0, "the grip moved the back face");
    }
}

fn vertical(view: &str) {
    let mut h = app(&format!(
        "{BOXES}\n{}\n{view} {}",
        r#"component {"family":"Rear Box","type":"Standard","at":[5000,600]}"#,
        r#"{"start":[4000,-2000],"end":[7000,-2000],"name":"Front"}"#
    ));
    let id = find(&h, |e| matches!(e, Element::Section(_) | Element::Elevation(_)));
    h.state_mut().open_sheet(Sheet::Section(id));
    h.run();
    h.run();
    let at = h.state().screen(P2(1300., 400.));
    other_after_tab(&mut h, at, view);
}

#[test]
fn tab_reaches_the_instance_behind_the_front_one_in_a_section() {
    vertical("section");
}

#[test]
fn tab_reaches_the_instance_behind_the_front_one_in_an_elevation() {
    vertical("elevation");
}

// The front component and a rear component cover the three test points. Short of y=600, only
// the left end of the sloped child remains. The other child lies entirely beyond that plane.
const NESTED_CLIP: &str = r#"family {"name":"Front Box","category":"generic","types":{"Standard":{}},"forms":[{"profile":[[0,0],[1800,0],[1800,200],[0,200]],"to":900}]}
family {"name":"Front Box","nest":{"name":"Sloped Child","definition":{"category":"generic","shared":true,"types":{"Standard":{}},"forms":[{"profile":[[200,450],[1100,900],[1100,1100],[200,650]],"to":300}]}}}
family {"name":"Front Box","nested_instance":{"family":"Sloped Child","type":"Standard","offset":300}}
family {"name":"Front Box","nest":{"name":"Far Child","definition":{"category":"generic","shared":true,"types":{"Standard":{}},"forms":[{"profile":[[1300,800],[1500,800],[1500,1000],[1300,1000]],"to":300}]}}}
family {"name":"Front Box","nested_instance":{"family":"Far Child","type":"Standard","offset":300}}
family {"name":"Rear Box","category":"generic","types":{"Standard":{}},"forms":[{"profile":[[0,0],[1800,0],[1800,150],[0,150]],"to":900}]}
component {"family":"Front Box","type":"Standard","at":[5000,0]}
component {"family":"Rear Box","type":"Standard","at":[5000,250]}
section {"start":[4000,-2000],"end":[7800,-2000],"depth":2600}"#;

fn tab_skips_clipped_nested_geometry(h: &mut Harness<BimApp>, view: &str, screen: impl Fn(&BimApp, f64) -> Pos2) {
    let front = find(h, |e| matches!(e, Element::Component(c) if c.family == "Front Box"));
    let rear = find(h, |e| matches!(e, Element::Component(c) if c.family == "Rear Box"));
    let sloped = find(h, |e| matches!(e, Element::Nested(n) if n.family == "Sloped Child"));
    find(h, |e| matches!(e, Element::Nested(n) if n.family == "Far Child"));
    for (x, child, part) in [(6400., None, "fully clipped child"), (5900., None, "clipped end"), (5300., Some(sloped), "kept end")] {
        let at = screen(h.state(), x);
        click_at(h, at);
        assert_eq!(h.state().selection, [front], "{part} in {view} starts at the front owner");
        for id in child.into_iter().chain([rear, front]) {
            h.hover_at(at);
            h.run();
            key(h, Key::Tab);
            assert_eq!(h.state().nested_tab.current(), Some(id), "{part} in {view}");
            if child == Some(id)
                && let Some(dir) = std::env::var_os("BIMCRAFT_PROJECT_TAB_CAPTURE")
            {
                h.render().unwrap().save(std::path::Path::new(&dir).join(format!("tab-clipped-nested-{view}.png"))).unwrap();
            }
            click_at(h, at);
            assert_eq!(h.state().selection, [id], "Tab and click at the {part} in {view}");
        }
    }
}

#[test]
fn tab_skips_clipped_shared_children_in_a_section() {
    let mut h = app(NESTED_CLIP);
    let section = find(&h, |e| matches!(e, Element::Section(_)));
    h.state_mut().open_sheet(Sheet::Section(section));
    h.run();
    h.run();
    tab_skips_clipped_nested_geometry(&mut h, "section", |app, x| app.screen(P2(x - 4000., 450.)));
}

#[test]
fn tab_skips_clipped_shared_children_in_a_3d_section_box() {
    let mut h = app(NESTED_CLIP);
    h.state_mut().run("section_box", json!({"min": [4800, -300, -500], "max": [7000, 600, 1200]}));
    press(&mut h, "Default 3D View");
    let camera = h.state().orbit.camera.unwrap();
    h.state_mut().orbit.camera =
        Some(bimcraft_core::view3d::Camera { azimuth: -90., elevation: 0., target: [5900., 0., 450.], scale: 0.3, lens: None, ..camera });
    h.run();
    tab_skips_clipped_nested_geometry(&mut h, "3d", |app, x| app.screen3([x, 0., 450.]));
}

#[test]
fn tab_reaches_the_shared_child_whose_solid_fills_the_3d_section_box() {
    let mut h = app(
        r#"family {"name":"Host","category":"generic","options":{"cut_in_views":true},"types":{"Standard":{}},"forms":[{"profile":[[0,-900],[1000,-900],[1000,-700],[0,-700]],"to":1000}]}
family {"name":"Host","nest":{"name":"Enclosing Child","definition":{"category":"generic","shared":true,"types":{"Standard":{}},"forms":[{"profile":[[-400,-400],[1400,-400],[1400,1400],[-400,1400]],"from":-400,"to":1400}]}}}
family {"name":"Host","nested_instance":{"family":"Enclosing Child","type":"Standard"}}
family {"name":"Host","nest":{"name":"Far Sibling","definition":{"category":"generic","shared":true,"types":{"Standard":{}},"forms":[{"profile":[[0,1450],[1000,1450],[1000,1700],[0,1700]],"to":1000}]}}}
family {"name":"Host","nested_instance":{"family":"Far Sibling","type":"Standard"}}
family {"name":"Rear","category":"generic","types":{"Standard":{}},"forms":[{"profile":[[200,400],[700,400],[700,500],[200,500]],"from":300,"to":700}]}
component {"family":"Host","type":"Standard","at":[5000,0]}
component {"family":"Rear","type":"Standard","at":[5000,0]}"#,
    );
    let host = find(&h, |e| matches!(e, Element::Component(c) if c.family == "Host"));
    let rear = find(&h, |e| matches!(e, Element::Component(c) if c.family == "Rear"));
    let child = find(&h, |e| matches!(e, Element::Nested(n) if n.family == "Enclosing Child"));
    find(&h, |e| matches!(e, Element::Nested(n) if n.family == "Far Sibling"));
    h.state_mut().run("section_box", json!({"min": [5000, 0, 0], "max": [6000, 1000, 1000]}));
    press(&mut h, "Default 3D View");
    let camera = h.state().orbit.camera.unwrap();
    h.state_mut().orbit.camera =
        Some(bimcraft_core::view3d::Camera { azimuth: -90., elevation: 0., target: [5500., 0., 500.], scale: 0.3, lens: None, ..camera });
    h.run();
    let (caps, _) = h.state().orbit.caps_shown();
    let caps = caps.unwrap();
    assert!(!caps.tris.is_empty() && caps.tris.iter().all(|t| t.owner == host));
    let at = h.state().screen3([5300., 0., 400.]);
    click_at(&mut h, at);
    assert_eq!(h.state().selection, [host], "the filled cap picks the enclosing child's host first");
    for id in [child, rear, host] {
        key(&mut h, Key::Tab);
        assert_eq!(h.state().nested_tab.current(), Some(id), "only the enclosing child supplies a cap");
        if id == child
            && let Some(dir) = std::env::var_os("BIMCRAFT_PROJECT_TAB_CAPTURE")
        {
            h.render().unwrap().save(std::path::Path::new(&dir).join("tab-cap-child.png")).unwrap();
        }
        click_at(&mut h, at);
        assert_eq!(h.state().selection, [id]);
    }
    h.state_mut().cut_fills_3d = false;
    h.run();
    h.run();
    assert!(h.state().orbit.caps_shown().0.is_none());
    click_at(&mut h, at);
    assert_eq!(h.state().selection, [rear], "with the box hollow, only the component inside it has a surface here");
    key(&mut h, Key::Tab);
    assert_eq!(h.state().nested_tab.current(), Some(rear));
    if let Some(dir) = std::env::var_os("BIMCRAFT_PROJECT_TAB_CAPTURE") {
        h.render().unwrap().save(std::path::Path::new(&dir).join("tab-hollow-rear.png")).unwrap();
    }
    click_at(&mut h, at);
    assert_eq!(h.state().selection, [rear]);
}

fn with_child_visibility(visibility: &str) -> String {
    // The first extrusion of height 300 in this fixture is the Sloped Child's only form.
    NESTED_CLIP.replacen(r#""to":300"#, &format!(r#""to":300,"visibility":{visibility}"#), 1)
}

fn assert_child_or_rear(h: &mut Harness<BimApp>, at: Pos2, visible: bool) {
    let front = find(h, |e| matches!(e, Element::Component(c) if c.family == "Front Box"));
    let rear = find(h, |e| matches!(e, Element::Component(c) if c.family == "Rear Box"));
    let child = find(h, |e| matches!(e, Element::Nested(n) if n.family == "Sloped Child"));
    click_at(h, at);
    assert_eq!(h.state().selection, [front]);
    h.hover_at(at);
    h.run();
    key(h, Key::Tab);
    let expected = if visible { child } else { rear };
    assert_eq!(h.state().nested_tab.current(), Some(expected), "visibility control: visible={visible}");
    click_at(h, at);
    assert_eq!(h.state().selection, [expected]);
}

#[test]
fn tab_respects_shared_child_form_visibility_in_front_section() {
    for (visibility, visible) in [("{}", true), (r#"{"front_back":false}"#, false)] {
        let mut h = app(&with_child_visibility(visibility));
        let section = find(&h, |e| matches!(e, Element::Section(_)));
        h.state_mut().open_sheet(Sheet::Section(section));
        h.run();
        h.run();
        let at = h.state().screen(P2(1300., 450.));
        assert_child_or_rear(&mut h, at, visible);
    }
}

#[test]
fn tab_respects_shared_child_form_visibility_in_uncut_3d() {
    for (visibility, visible) in [("{}", true), (r#"{"only_when_cut":true}"#, false)] {
        let mut h = app(&with_child_visibility(visibility));
        press(&mut h, "Default 3D View");
        let camera = h.state().orbit.camera.unwrap();
        h.state_mut().orbit.camera = Some(bimcraft_core::view3d::Camera {
            azimuth: -90.,
            elevation: 0.,
            target: [5900., 0., 450.],
            scale: 0.3,
            lens: None,
            ..camera
        });
        h.run();
        let at = h.state().screen3([5300., 0., 450.]);
        assert_child_or_rear(&mut h, at, visible);
    }
}

#[test]
fn tab_picks_a_cut_only_shared_child_at_the_section_plane() {
    let script = with_child_visibility(r#"{"only_when_cut":true}"#)
        .replacen(r#""category":"generic""#, r#""category":"generic","options":{"cut_in_views":true}"#, 1)
        .replacen("[[0,0],[1800,0],[1800,200],[0,200]]", "[[700,0],[1800,0],[1800,700],[700,700]]", 1)
        .replace("-2000", "550");
    let mut h = app(&script);
    let section = find(&h, |e| matches!(e, Element::Section(_)));
    let host = find(&h, |e| matches!(e, Element::Component(c) if c.family == "Front Box"));
    let child = find(&h, |e| matches!(e, Element::Nested(n) if n.family == "Sloped Child"));
    h.state_mut().open_sheet(Sheet::Section(section));
    h.run();
    h.run();
    // At x=5300 only the child's cut supplies visible host geometry. At x=5900 the host is
    // also cut, but over a stretch where the child lies strictly beyond the section plane.
    for (x, expected) in [(5300., child), (5900., host)] {
        let at = h.state().screen(P2(x - 4000., 450.));
        click_at(&mut h, at);
        assert_eq!(h.state().selection, [host], "the section draws the host at x={x}");
        h.hover_at(at);
        h.run();
        key(&mut h, Key::Tab);
        assert_eq!(h.state().nested_tab.current(), Some(expected), "cut-only child at x={x}");
        click_at(&mut h, at);
        assert_eq!(h.state().selection, [expected]);
    }
}

/// With a section tiled beside the 3D view, or the 3D view beside the section, drawn before it or after it, the view the
/// pointer is over keeps what Tab has come to.
#[test]
fn tab_over_overlapping_instances_stays_with_another_view_beside_it() {
    for (in_3d, other_first) in [(true, false), (true, true), (false, false), (false, true)] {
        let what = format!("in 3D: {in_3d}, the other first: {other_first}");
        let mut h = app(&format!(
            "{BOXES}\n{}\n{}",
            r#"component {"family":"Rear Box","type":"Standard","at":[5000,700]}"#,
            r#"section {"start": [4000, -1000], "end": [7000, -1000], "depth": 4000}"#
        ));
        h.set_size(vec2(1800., 1000.));
        let section = Sheet::Section(ids(&h, "section")[0]);
        let (active, other) = if in_3d { (Sheet::View3D, section) } else { (section, Sheet::View3D) };
        h.state_mut().open_sheet(other);
        h.run();
        h.state_mut().open_sheet(active);
        h.run();
        h.state_mut().views = if other_first { vec![other, active] } else { vec![active, other] };
        press(&mut h, "View");
        from_list(&mut h, "Windows", "Tile Views");
        h.run_steps(4);
        assert_eq!(h.state().sheet, active, "{what}");
        let point = [5300.0, 0.0, 400.0];
        let at = if in_3d {
            let c = h.state().orbit.camera.unwrap();
            h.state_mut().orbit.camera =
                Some(bimcraft_core::view3d::Camera { azimuth: -90., elevation: 0., target: point, scale: 0.2, lens: None, ..c });
            h.run_steps(4);
            h.state().screen3(point)
        } else {
            let Sheet::Section(id) = section else { panic!("a section") };
            let shown = h.state().canvas.view(id).unwrap();
            let (cam, _) = bimcraft_core::render::section_camera(&h.state().session.model, id, shown).unwrap();
            let (x, y, _) = cam.project(point);
            h.state().canvas.rect.min + vec2(x as f32, y as f32)
        };
        let boxed = |name: &str| find(&h, |e| matches!(e, Element::Component(c) if c.family == name));
        let (front, rear) = (boxed("Front Box"), boxed("Rear Box"));
        click_at(&mut h, at);
        assert_eq!(h.state().selection, [front], "{what}");
        h.hover_at(at);
        h.run();
        key(&mut h, Key::Tab);
        h.run_steps(3);
        assert_eq!(h.state().nested_tab.current(), Some(rear), "{what}: the rear box stays lit");
        click_at(&mut h, at);
        assert_eq!(h.state().selection, [rear], "{what}: and a click takes it");
    }
}
