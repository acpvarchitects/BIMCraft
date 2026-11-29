use super::*;
use crate::editor::select_box::Picked;
use bimcraft_core::graphics::Look;

/// Looking down on the perforated cabinet top, with its plinth directly below it.
fn cabinet_from_above() -> Harness<'static, BimApp> {
    let (mut h, _) = super::super::family_views::open(CABINET, "Cabinet");
    view(&mut h, None);
    let ed = ed_mut(&mut h);
    let cam = ed.orbit.camera.as_mut().unwrap();
    cam.elevation = 89.0;
    cam.azimuth = 0.0;
    h.run();
    h
}

/// Hover where the sample projects. Independently check the front surface of the displayed scene.
fn hover_on(h: &mut Harness<BimApp>, sample: [f64; 3], front: Part) {
    let ed = editor(h);
    let drawn = ed.drawn_3d().unwrap();
    let cam = drawn.cam;
    let (x, y, _) = cam.project(sample);
    let staged = ed.scene3d.as_ref().unwrap();
    let scene = &ed.orbit.scene.as_ref().unwrap().1;
    let face = scene.face_at(&cam, (x, y), &Look::of_3d(&staged.model)).expect("a drawn surface");
    assert_eq!(staged.part.get(&face.owner), Some(&front), "front surface at {sample:?}");
    let pointer = drawn.screen(h.state().view_rect, sample);
    h.hover_at(pointer);
    h.run();
}

#[test]
fn tab_through_a_hole_only_offers_the_solid_below_it() {
    let mut h = cabinet_from_above();
    // At x = −200 the top is solid. At x = 200 the through-hole spans the entire top's depth.
    hover_on(&mut h, [-200., 0., 750.], Part::Form(1));
    assert_eq!(editor(&h).views.stack, [Picked::Form(1), Picked::Form(0)]);
    hover_on(&mut h, [200., 0., 750.], Part::Form(0));
    assert_eq!(editor(&h).views.stack, [Picked::Form(0)], "the top has no material on this ray");
    key(&mut h, Key::Tab);
    assert_eq!(editor(&h).lit(), Some(Picked::Form(0)));
}

#[test]
fn tab_skips_a_solid_entirely_outside_the_3d_section_box() {
    let mut h = cabinet_from_above();
    let point = [-200., 0., 250.];
    hover_on(&mut h, point, Part::Form(1));
    assert_eq!(editor(&h).views.stack, [Picked::Form(1), Picked::Form(0)]);
    ed_mut(&mut h).views.kept.section_box = Some(([-450., -450., -10.], [450., 450., 400.]));
    h.run();
    hover_on(&mut h, point, Part::Form(0));
    assert_eq!(editor(&h).views.stack, [Picked::Form(0)], "the 700–800 mm top is entirely outside the box");
    key(&mut h, Key::Tab);
    assert_eq!(editor(&h).lit(), Some(Picked::Form(0)));
}

#[test]
fn the_geometry_pick_lists_cut_forms_at_material_and_omit_them_through_a_void() {
    use bimcraft_core::family::views::{part_at_3d, parts_at_3d};
    let h = cabinet_from_above();
    let ed = editor(&h);
    let f = ed.draft_family().unwrap();
    let values = ed.values();
    let cam = ed.drawn_3d().unwrap().cam;
    for (x, expected) in [(-200., vec![Part::Form(1), Part::Form(0)]), (200., vec![Part::Form(0)])] {
        let (px, py, _) = cam.project([x, 0., 750.]);
        assert_eq!(parts_at_3d(&f, &values, &cam, (px, py)), expected, "stack at x = {x}");
        assert_eq!(part_at_3d(&f, &values, &cam, (px, py)), expected.first().copied(), "front at x = {x}");
    }
}
