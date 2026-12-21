//! Face image placement and linked image maintenance through the desktop.
use super::*;

use bimcraft_core::face_image::FaceImage;

fn image<'a>(h: &'a Harness<'_, BimApp>, id: Id) -> &'a FaceImage {
    let Some(Element::FaceImage(image)) = h.state().session.model.elements.get(id) else { panic!("face image {id}") };
    image
}

fn choose_photo(h: &mut Harness<BimApp>, project_folder: &std::path::Path) {
    let photos = project_folder.join("photos");
    std::fs::create_dir(&photos).unwrap();
    let photo = photos.join("elevation.png");
    let rgba = [81, 57, 193, 255].repeat(64 * 32);
    std::fs::write(&photo, bimcraft_core::render::rgba_png(64, 32, &rgba).unwrap()).unwrap();
    h.state_mut().session.execute("save", &json!({"path":project_folder.join("face.bimc")})).unwrap();

    press(h, "Insert");
    press_in_panel(h, "Import", "Image");
    press(h, "Face Image");
    press(h, "Choose Photo…");
    let sender = crate::dialog::BEGUN.with(|b| b.borrow_mut().pop()).unwrap();
    sender.send(Some(vec![photo])).unwrap();
    h.run();
    assert_eq!(h.state().face_image_prompt(), "Pick a face for the image.");
}

fn pick_face(h: &mut Harness<BimApp>, at: Pos2) {
    click_at(h, at);
    assert_eq!(h.state().face_image_prompt(), "Pick a point on the photo, then the matching point on the face.", "{:?}", h.state().status);
    // A view click between pairs is harmless until the preview supplies a reference pixel.
    click_at(h, at);
    assert!(!h.state().picking_face_image());
    assert!(!h.state().status.error, "{:?}", h.state().status);
}

fn apply_draft(h: &mut Harness<BimApp>) {
    let draft = h.state().face_image.as_ref().expect("the registration editor");
    let (controls, hit) = draft.apply_test_state();
    let hit = hit.expect("the registration editor's Apply button");
    let at = hit.rect.center();
    assert_eq!(controls.len(), 2, "reference pairs before Apply: {controls:?}");
    assert!(hit.enabled, "Apply is disabled with {controls:?}: {hit:?}");
    assert!(hit.clip.contains(at), "Apply is clipped: {hit:?}");
    assert_eq!(h.ctx.layer_id_at(at), Some(hit.layer), "Apply is covered: {hit:?}");
    click_at(h, at);
}

fn match_photo_points(h: &mut Harness<BimApp>, points: [P2; 2], screen: impl Fn(&Harness<BimApp>, P2) -> Pos2) -> Id {
    for (f, uv) in [0.25, 0.75].into_iter().zip(points) {
        let preview = h.get_by_role_and_label(Role::Image, "Image").rect();
        click_at(h, pos2(preview.left() + preview.width() * f, preview.top() + preview.height() * f));
        assert!(h.state().picking_face_image(), "the photo point waits for a face point");
        let at = screen(h, uv);
        click_at(h, at);
        assert!(!h.state().picking_face_image(), "the face point completes the pair");
    }
    apply_draft(h);
    let made = ids(h, "faceimage");
    let &[id] = made.as_slice() else { panic!("expected one face image, got {made:?}: {:?}", h.state().status) };
    assert_eq!(h.state().selection, [id]);
    assert_eq!(image(h, id).path, "photos/elevation.png");
    assert!(image(h, id).controls[0].pixel.dist(P2(16.0, 8.0)) < 0.1);
    assert!(image(h, id).controls[1].uv.dist(points[1]) < 40.0);
    assert_eq!(image(h, id).opacity, 0.5);
    id
}

#[test]
fn match_photo_points_in_section_and_maintain_the_saved_link() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = wide(survey_sketch::WALL);
    let view = h.state_mut().session.execute("section", &json!({"start":[7000,1000],"end":[-1000,1000]})).unwrap()["id"].as_u64().unwrap();
    h.state_mut().open_sheet(Sheet::Section(view));
    h.run();
    choose_photo(&mut h, dir.path());
    let first_face = survey_sketch::point(&h, P2(2300.0, 1700.0));
    pick_face(&mut h, first_face);

    press(&mut h, "Add Point");
    press(&mut h, "Add Point");
    apply_draft(&mut h);
    assert!(ids(&h, "faceimage").is_empty());
    assert_eq!(h.state().status.text, "Pick a point on the photo, then the matching point on the face.");
    press(&mut h, "Remove Point");
    press(&mut h, "Remove Point");

    let id = match_photo_points(&mut h, [P2(2300.0, 1700.0), P2(3600.0, 1000.0)], survey_sketch::point);

    h.state_mut().selection.clear();
    h.run();
    press(&mut h, "Insert");
    press_in_panel(&mut h, "Import", "Image");
    press(&mut h, "Face Images");
    press(&mut h, "Edit");
    press(&mut h, "Cancel");
    assert_eq!(ids(&h, "faceimage"), [id]);

    press_in_panel(&mut h, "Import", "Image");
    press(&mut h, "Face Images");
    press(&mut h, "Delete");
    assert!(ids(&h, "faceimage").is_empty());
    assert!(h.state_mut().run("undo", json!({})).is_some());
    assert_eq!(ids(&h, "faceimage"), [id]);
}

#[test]
fn match_photo_points_in_3d() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = wide(survey_sketch::WALL);
    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    let host = gid(&h, ids(&h, "wall")[0]);
    let face = bimcraft_core::face::FaceId::Exterior;
    let chart = h.state().session.model.face_chart(host, face).unwrap();
    let centre = P2(3000.0, 1500.0);
    let mut camera = h.state().orbit.camera.unwrap();
    let [nx, ny, _] = chart.normal(centre);
    (camera.azimuth, camera.elevation, camera.target, camera.lens) = (ny.atan2(nx).to_degrees(), 0.0, chart.point(centre), None);
    h.state_mut().orbit.camera = Some(camera);
    h.run();
    choose_photo(&mut h, dir.path());
    assert_eq!(h.state().sheet, Sheet::View3D);
    let at = h.state().screen3(chart.point(centre));
    pick_face(&mut h, at);

    let id = match_photo_points(&mut h, [P2(2300.0, 1700.0), P2(3600.0, 1000.0)], |h, uv| h.state().screen3(chart.point(uv)));
    assert_eq!((image(&h, id).host, image(&h, id).face), (host, face));
}

#[test]
fn match_photo_points_in_unrolled_view() {
    use bimcraft_core::unrolled::{Facing, developed_uv};

    let dir = tempfile::tempdir().unwrap();
    let mut h = wide(r#"wall {"points":[[0,0],[6800,0]],"arc":90,"height":3900}"#);
    let id = ids(&h, "wall")[0];
    let host = gid(&h, id);
    let face = bimcraft_core::face::FaceId::Exterior;
    let chart = h.state().session.model.face_chart(host, face).unwrap();
    h.state_mut().open_unrolled(id, face);
    h.run();
    choose_photo(&mut h, dir.path());
    assert_eq!(h.state().sheet, Sheet::Unrolled);

    let screen = |h: &Harness<BimApp>, uv| {
        let app = h.state();
        let view = app.canvas.view(crate::unrolled::CAMERA).expect("the unrolled camera");
        let (x, y) = view.px(Facing::of(&chart).map(developed_uv(&chart, uv)));
        app.view_rect.min + vec2(x, y)
    };
    let at = screen(&h, P2(2600.0, 1700.0));
    pick_face(&mut h, at);
    let id = match_photo_points(&mut h, [P2(2600.0, 1700.0), P2(4100.0, 1000.0)], screen);
    assert_eq!((image(&h, id).host, image(&h, id).face), (host, face));
}
