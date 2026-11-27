//! Painted finishes in section and elevation images.
use serde_json::{Value, json};

use crate::component_paint_tests::{OTHER, boxed, gstr, paint, project, rect, run};
use crate::engine::Session;
use crate::ids::Id;

/// A project as [`project`]'s, its family `Box` also with a post 200 square from 0 to 600 at (400..600, 150..350), standing
/// over the box's top; and a material `Tile` whose surface is a model pattern of lines running east, 100 apart.
fn tiled() -> (Session, Id) {
    let (mut s, id) = project();
    run(&mut s, "fill_pattern", json!({"name": "Tiles", "target": "model", "lines": [{"angle": 0, "spacing": 100}]}));
    run(&mut s, "material", json!({"name": "Tile", "color": [200, 200, 200], "surface": "Tiles"}));
    let post = json!({"guid": gstr(OTHER + 1), "sketch": rect(41, 400.0, 150.0, 600.0, 350.0), "from": 0, "to": 600});
    run(&mut s, "family", json!({"name": "Box", "forms": [boxed(), post]}));
    (s, id)
}

/// How dark section `id`'s picture is at model point `(x, z)` on the line it looks along from `start_x`: the darkest of the
/// pixels within two of it up and down, as the sum of its channels.
fn darkest(s: &Session, id: Id, x: f64, z: f64) -> u32 {
    let view = crate::render::View { angle: 0.0, scale: 0.5, cx: 1500.0, cy: 150.0, width: 800, height: 400 };
    let img = crate::render::section_picture(&s.model, id, view, &[]).unwrap();
    let (px, py) = (400.0 + (x + 1000.0 - 1500.0) * 0.5, 200.0 - (z - 150.0) * 0.5);
    (-2..=2)
        .map(|k| {
            let c = img.color(px, py + f64::from(k));
            u32::from(c.0) + u32::from(c.1) + u32::from(c.2)
        })
        .min()
        .unwrap_or(0)
}

#[test]
fn a_painted_front_face_shows_its_pattern_in_an_elevation_only_where_nothing_nearer_hides_it() {
    let (mut s, id) = tiled();
    // A box of `Other`'s, 200 high, standing between the elevation and the right part of the box's front (x 600 to 1400).
    run(&mut s, "component", json!({"family": "Other", "type": "X", "at": [600, -900]}));
    // Looking north from y = -1000, its line from x = -1000.
    let section = run(&mut s, "section", json!({"start": [-1000, -1000], "end": [2000, -1000]}))["id"].as_u64().unwrap();
    let paper = darkest(&s, section, 300.0, 100.0);
    assert!(paper > 700, "the front face is paper in hidden line: {paper}");
    // Its front, side 1 (y = 0), painted Tile: its courses, every 100 up, show where nothing is nearer.
    paint(&mut s, id, json!({"side": gstr(1)}), json!("Tile"));
    assert!(darkest(&s, section, 300.0, 100.0) < 600, "a course at 100 on the front's left part");
    assert!(darkest(&s, section, 300.0, 250.0) > 700, "between courses, paper");
    assert!(darkest(&s, section, 800.0, 100.0) > 700, "none on Other's nearer face, which hides the front there");
    // Painted on its back (side 3), which faces away, nothing shows.
    paint(&mut s, id, json!({"side": gstr(1)}), Value::Null);
    paint(&mut s, id, json!({"side": gstr(3)}), json!("Tile"));
    assert!(darkest(&s, section, 300.0, 100.0) > 700, "a face turned away shows no pattern");
}

/// How dark the picture of section `id` (its line from x = -1000) is at model point `(x, z)`, drawn at `scale` px a mm centred
/// there: the darkest of the pixels within two of it up and down, as the sum of its channels.
fn darkest_at(s: &Session, id: Id, scale: f64, x: f64, z: f64) -> u32 {
    let view = crate::render::View { angle: 0.0, scale, cx: x + 1000.0, cy: z, width: 400, height: 400 };
    let img = crate::render::section_picture(&s.model, id, view, &[]).unwrap();
    (-2..=2)
        .map(|k| {
            let c = img.color(200.0, 200.0 + f64::from(k));
            u32::from(c.0) + u32::from(c.1) + u32::from(c.2)
        })
        .min()
        .unwrap_or(0)
}

/// A project with the `Tiles` pattern's material, family `name` of `forms`, a component of it at the origin and a section
/// looking north at it from y = -1000.
fn faced(name: &str, forms: Value) -> (Session, Id, Id) {
    let mut s = Session::new();
    run(&mut s, "fill_pattern", json!({"name": "Tiles", "target": "model", "lines": [{"angle": 0, "spacing": 100}]}));
    run(&mut s, "material", json!({"name": "Tile", "color": [200, 200, 200], "surface": "Tiles"}));
    run(&mut s, "family", json!({"name": name, "category": "generic", "types": {"T": {}}, "forms": forms}));
    let id = run(&mut s, "component", json!({"family": name, "type": "T", "at": [0, 0]}))["id"].as_u64().unwrap();
    let section = run(&mut s, "section", json!({"start": [-1000, -1000], "end": [3000, -1000]}))["id"].as_u64().unwrap();
    (s, id, section)
}

/// cp's review of #91: the face a picture shows is the triangle's own, not one found again by where its middle is. A part
/// revolve's cap, a disc bounded by a circle, painted: its courses show in an elevation at a zoom finer than the default.
#[test]
fn a_painted_cap_of_a_part_revolve_shows_its_pattern_in_an_elevation_close_up() {
    let ring = json!([{"centre": [400, 300], "radius": 100}, {"start": [0, 0], "end": [0, 100], "axis": true}]);
    let (mut s, id, section) = faced(
        "Ring",
        json!([{"guid": gstr(800), "sketch": ring, "host": {"plane": "9e3c0a10-1f0b-4d8c-8a5e-0000000000a2"}, "from": 0, "to": 90}]),
    );
    // The cap the elevation sees, in the family's xz plane at y = 0.
    let face = s.model.component_face(id, [400.0, 0.0, 330.0], [0.0, -1.0, 0.0]).expect("the cap at y = 0").face;
    assert!(darkest_at(&s, section, 4.0, 400.0, 300.0) > 700, "paper before");
    run(&mut s, "paint", json!({"id": id, "form": gstr(800), "face": face, "material": "Tile"}));
    assert!(darkest_at(&s, section, 4.0, 400.0, 300.0) < 600, "its course at 300, close up");
    assert!(darkest_at(&s, section, 4.0, 400.0, 250.0) > 700, "between courses");
}

/// A painted side with a round void through it: the side's triangles round the hole show its pattern, close up.
#[test]
fn a_painted_side_round_a_round_void_shows_its_pattern_in_an_elevation_close_up() {
    let void = json!({"guid": gstr(820), "sketch": [{"centre": [500, 150], "radius": 60}], "host": {"plane": "9e3c0a10-1f0b-4d8c-8a5e-0000000000a2"},
                      "from": -100, "to": 600, "void": true});
    let (mut s, id, section) = faced("Holed", json!([boxed(), void]));
    paint(&mut s, id, json!({"side": gstr(1)}), json!("Tile"));
    // Beside the hole, on the course at 200, and just over the hole's top on the course at 300 (the box is 300 high: under it).
    assert!(darkest_at(&s, section, 4.0, 580.0, 200.0) < 600, "a course beside the hole");
    assert!(darkest_at(&s, section, 4.0, 500.0, 230.0) > 700, "between courses over the hole");
    assert!(darkest_at(&s, section, 4.0, 200.0, 100.0) < 600, "a course away from it");
}

/// Two pieces whose fronts lie on each other, painted apart: the first's a material of a pattern, the second's one of none.
/// The picture's frontmost triangle (the first piece's, drawn first) says which face it is, and so which paint; found again
/// by where its middle is, it could be either.
#[test]
fn of_two_pieces_whose_fronts_coincide_the_frontmost_ones_paint_shows() {
    let a = json!({"guid": gstr(840), "sketch": rect(841, 0.0, 0.0, 1000.0, 500.0), "from": 0, "to": 300});
    let b = json!({"guid": gstr(850), "sketch": rect(851, 0.0, 0.0, 1000.0, 200.0), "from": 0, "to": 300});
    let (mut s, id, section) = faced("Pair", json!([a, b]));
    run(&mut s, "material", json!({"name": "Plain", "color": [90, 90, 200]}));
    run(&mut s, "paint", json!({"id": id, "form": gstr(840), "face": {"side": gstr(841)}, "material": "Tile"}));
    run(&mut s, "paint", json!({"id": id, "form": gstr(850), "face": {"side": gstr(851)}, "material": "Plain"}));
    assert!(darkest_at(&s, section, 0.5, 300.0, 100.0) < 600, "the first piece's front, painted Tile, shows its courses");
}

#[test]
fn drafting_surface_spacing_uses_logical_scale_at_both_pixel_densities() {
    use crate::render::{SectionWork, View, section_camera, section_pixels_cancellable};
    let (mut s, id) = tiled();
    run(&mut s, "fill_pattern", json!({"name":"Draft courses","target":"drafting","lines":[{"angle":0,"spacing":10}]}));
    run(&mut s, "material", json!({"name":"Draft tiles","color":[200,200,200],"surface":"Draft courses"}));
    paint(&mut s, id, json!({"side":gstr(1)}), json!("Draft tiles"));
    let section = run(&mut s, "section", json!({"start":[-1000,-1000],"end":[2000,-1000]}))["id"].as_u64().unwrap();
    let work = SectionWork::new(&s.model);
    let view = View { angle: 0.0, scale: 0.5, cx: 1500.0, cy: 150.0, width: 800, height: 400 };
    for dpi in [1u32, 2] {
        let pixels = View { width: view.width * dpi, height: view.height * dpi, scale: view.scale * f64::from(dpi), ..view };
        let (cam, _) = section_camera(&s.model, section, pixels).unwrap();
        let image = section_pixels_cancellable(&s.model, &work, section, (view, pixels), &[], &|| false).unwrap();
        let darkest = |z| {
            let (x, y, _) = cam.project([300.0, 0.0, z]);
            (-1..=1)
                .map(|dy| {
                    let c = image.color(x, y + f64::from(dy));
                    u32::from(c.0) + u32::from(c.1) + u32::from(c.2)
                })
                .min()
                .unwrap()
        };
        assert!(darkest(100.0) < 600, "a course at 100 mm at {dpi}x");
        assert!(darkest(50.0) > 700, "white between courses at {dpi}x");
    }
}
