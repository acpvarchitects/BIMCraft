//! An image placed in a view, as Revit's Insert > Image and Link Image: a PNG or a JPEG drawn under the model in the plans of
//! its level, its pixels where it stands, listed by Manage Links and the Asset Manager, and read again when it's linked.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::geom::P2;
use crate::render::{self, Rgb, View};

const LEVEL: u64 = 100000;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

/// A folder of this test's own, empty.
fn dir(test: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bimcraft-image-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A PNG of `w` by `h` px, its left half `left` and its right half `right`, at `path`.
fn picture(path: &std::path::Path, w: u32, h: u32, left: [u8; 3], right: [u8; 3]) {
    let rgba: Vec<u8> = (0..h)
        .flat_map(|_| {
            (0..w).flat_map(move |x| {
                let [r, g, b] = if x < w / 2 { left } else { right };
                [r, g, b, 255]
            })
        })
        .collect();
    let png = tiny_skia::Pixmap::from_vec(rgba, tiny_skia::IntSize::from_wh(w, h).unwrap()).unwrap().encode_png().unwrap();
    std::fs::write(path, png).unwrap();
}

/// The colour the plan of Level 1 draws at `p`, in a view 8 m across about it.
fn colour_at(s: &Session, p: P2) -> Rgb {
    let view = View { angle: 0.0, scale: 0.1, cx: p.0, cy: p.1, width: 800, height: 800 };
    let pm = tiny_skia::Pixmap::decode_png(&render::png(&render::draw(&s.model, LEVEL, view)).unwrap()).unwrap();
    let (x, y) = view.px(p);
    let c = pm.pixel(x as u32, y as u32).unwrap();
    Rgb(c.red(), c.green(), c.blue())
}

const RED: [u8; 3] = [220, 20, 20];
const BLUE: [u8; 3] = [20, 20, 220];
const GREEN: [u8; 3] = [20, 200, 20];

#[test]
fn material_edits_keep_placed_pictures_and_pdf_pages() {
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("site.png");
    picture(&png, 40, 20, RED, BLUE);
    let pdf = dir.path().join("plans.pdf");
    let mut s = Session::new();
    let sheet = run(&mut s, "sheet", json!({}))["id"].as_u64().unwrap();
    run(&mut s, "export", json!({"format": "pdf", "view": sheet, "path": pdf}));

    let raster = run(&mut s, "image", json!({"path": png, "width": 1000}));
    let page = run(&mut s, "image", json!({"path": pdf, "link": true}));
    let raster_picture = raster["picture"].as_str().unwrap();
    let page_picture = page["picture"].as_str().unwrap();
    run(&mut s, "material", json!({"name": "Brick", "transparency": 30}));

    assert_eq!(s.model.materials["Brick"].transparency, 30);
    assert!(s.model.images.contains_key(raster_picture));
    assert!(s.model.images.contains_key(page_picture));
    assert!(s.model.pdfs.contains_key(page_picture));

    run(&mut s, "delete", json!({"ids": [page["id"]]}));
    run(&mut s, "material", json!({"name": "Brick", "transparency": 40}));
    assert!(s.model.images.contains_key(raster_picture));
    assert!(!s.model.images.contains_key(page_picture));
    assert!(!s.model.pdfs.contains_key(page_picture));
}

#[test]
fn an_image_is_drawn_in_its_levels_plan_where_it_stands_at_its_width() {
    let dir = dir("drawn");
    let path = dir.join("site.png");
    picture(&path, 40, 20, RED, BLUE);
    let mut s = Session::new();
    let v = run(&mut s, "image", json!({"path": path.to_string_lossy(), "at": [0, 0], "width": 4000}));
    assert_eq!((v["size"].clone(), v["height"].clone()), (json!([40, 20]), json!(2000.0)), "{v}");
    // 4 m across, 2 m up about its middle: red on the left, blue on the right.
    assert_eq!(colour_at(&s, P2(-1000.0, 0.0)), Rgb(RED[0], RED[1], RED[2]));
    assert_eq!(colour_at(&s, P2(1000.0, 500.0)), Rgb(BLUE[0], BLUE[1], BLUE[2]));
    assert_eq!(colour_at(&s, P2(3000.0, 0.0)), Rgb(255, 255, 255), "nothing past its edge");
    assert_eq!(colour_at(&s, P2(0.0, 1500.0)), Rgb(255, 255, 255), "nor over its top");
    // It moves as any element does.
    let id = v["id"].as_u64().unwrap();
    run(&mut s, "move", json!({"ids": [id], "by": [10_000, 0]}));
    assert_eq!(colour_at(&s, P2(-1000.0, 0.0)), Rgb(255, 255, 255));
    // Saved and opened again, it is there with its picture.
    let file = dir.join("p.bimc").to_string_lossy().into_owned();
    run(&mut s, "save", json!({"path": file}));
    let mut t = Session::new();
    run(&mut t, "open", json!({"path": file}));
    assert_eq!(colour_at(&t, P2(9000.0, 0.0)), Rgb(RED[0], RED[1], RED[2]));
}

#[test]
fn a_linked_image_is_listed_and_reloaded_and_an_imported_one_is_not() {
    let dir = dir("linked");
    let path = dir.join("logo.png");
    picture(&path, 10, 10, RED, RED);
    let mut s = Session::new();
    let a = run(&mut s, "image", json!({"path": path.to_string_lossy(), "width": 1000, "link": true}))["id"].as_u64().unwrap();
    let b =
        run(&mut s, "image", json!({"path": path.to_string_lossy(), "width": 1000, "at": [5000, 0], "link": true}))["id"].as_u64().unwrap();
    assert_eq!(s.model.images.len(), Session::new().model.images.len() + 1, "the same pixels are one picture");
    let rows = run(&mut s, "links", json!({"kind": "images"}))["images"].clone();
    assert_eq!(rows.as_array().unwrap().len(), 1, "{rows}");
    let ids: Vec<u64> = rows[0]["ids"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
    assert_eq!((rows[0]["status"].clone(), ids), (json!("loaded"), vec![a, b]), "{rows}");
    assert_eq!(rows[0]["name"], "logo.png");
    // The file changes; Reload reads it for both.
    picture(&path, 10, 10, GREEN, GREEN);
    let v = run(&mut s, "reload_image", json!({"id": a}));
    assert_eq!(v["images"], json!([a, b]), "{v}");
    assert_eq!(colour_at(&s, P2(5000.0, 0.0)), Rgb(GREEN[0], GREEN[1], GREEN[2]));
    // Reload From another file.
    let other = dir.join("logo2.png");
    picture(&other, 10, 10, BLUE, BLUE);
    run(&mut s, "reload_image", json!({"id": b, "path": other.to_string_lossy()}));
    assert_eq!(colour_at(&s, P2(0.0, 0.0)), Rgb(BLUE[0], BLUE[1], BLUE[2]));
    // The Asset Manager says where the picture is placed.
    let pictures = run(&mut s, "assets", json!({"kind": "pictures"}))["pictures"].clone();
    let used = pictures.as_array().unwrap().iter().find(|p| p["uses"] == 2).unwrap_or_else(|| panic!("{pictures}")).clone();
    assert_eq!(used["used_by"][0], json!({"kind": "element", "id": a, "category": "image"}));
    // One brought in without `link` is imported: there is no file to read again.
    let c = run(&mut s, "image", json!({"path": dir.join("logo.png").to_string_lossy(), "width": 1000}))["id"].as_u64().unwrap();
    let rows = run(&mut s, "links", json!({"kind": "images"}))["images"].clone();
    let row = rows.as_array().unwrap().iter().find(|r| r["ids"] == json!([c])).unwrap().clone();
    assert_eq!((row["status"].clone(), row["path"].clone()), (json!("imported"), Value::Null), "{rows}");
    let e = s.execute("reload_image", &json!({"id": c})).unwrap_err();
    assert!(e.contains("isn't linked"), "{e}");
}

#[test]
fn an_image_in_one_view_only_and_hostile_ones() {
    let dir = dir("view");
    let path = dir.join("a.png");
    picture(&path, 4, 4, RED, RED);
    let mut s = Session::new();
    let plan = run(&mut s, "duplicate_view", json!({"view": "Level 1"}))["id"].as_u64().unwrap();
    run(&mut s, "image", json!({"path": path.to_string_lossy(), "width": 2000, "view": plan}));
    assert_eq!(colour_at(&s, P2(0.0, 0.0)), Rgb(255, 255, 255), "not in the level's own plan");
    for bad in [
        json!({"path": path.to_string_lossy(), "width": -1}),
        json!({"path": path.to_string_lossy(), "width": f64::MAX}),
        json!({"path": path.to_string_lossy(), "at": [1e300, 0]}),
        json!({"path": dir.join("missing.png").to_string_lossy()}),
        json!({"picture": "img-nothing"}),
        json!({}),
    ] {
        let before = s.model.clone();
        assert!(s.execute("image", &bad).is_err(), "{bad}");
        assert_eq!(*s.model, *before);
    }
}

#[test]
fn a_pdfs_page_is_placed_at_its_papers_size_at_the_plans_scale_and_listed_on_the_pdf_tab() {
    let dir = dir("pdf");
    // A sheet of this project, written as a PDF: a page with a title block's lines on it.
    let mut a = Session::new();
    let sheet = run(&mut a, "sheet", json!({}))["id"].as_u64().unwrap();
    let file = dir.join("plans.pdf");
    run(&mut a, "export", json!({"format": "pdf", "view": sheet, "path": file}));
    let mut s = Session::new();
    let v = run(&mut s, "image", json!({"path": file.to_string_lossy(), "link": true}));
    let id = v["id"].as_u64().unwrap();
    let Some(crate::model::Element::Image(im)) = s.model.elements.get(id) else { panic!("{v}") };
    assert_eq!(im.page, Some(1));
    // Its paper at 1 : 100, the plan's scale.
    let paper = crate::graphics::scale_of(&s.model, LEVEL);
    let (w, h) = (v["width"].as_f64().unwrap(), v["height"].as_f64().unwrap());
    assert!(w > 100.0 * paper && w < 1300.0 * paper, "a sheet's width at the plan's scale: {v}");
    let size: Vec<u64> = v["size"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap()).collect();
    assert!(size[0].max(size[1]) <= crate::texture::MAX_PLACED_SIDE as u64 && size[0] > 1000, "drawn fine: {v}");
    assert!((w / h - size[0] as f64 / size[1] as f64).abs() < 0.01);
    // Something of the page is drawn, not all white.
    let view = View { angle: 0.0, scale: 800.0 / w, cx: 0.0, cy: 0.0, width: 800, height: 800 };
    let pm = tiny_skia::Pixmap::decode_png(&render::png(&render::draw(&s.model, LEVEL, view)).unwrap()).unwrap();
    assert!(pm.pixels().iter().any(|p| p.red() < 128), "the title block's lines");
    // The PDF tab lists it, not the Images tab, and Reload draws its page again.
    let links = run(&mut s, "links", json!({}));
    assert_eq!((links["pdf"].as_array().unwrap().len(), links["images"].as_array().unwrap().len()), (1, 0), "{links}");
    assert_eq!(links["pdf"][0]["status"], "loaded");
    run(&mut s, "reload_image", json!({"id": id}));
    // Not a PDF, or a page it hasn't, is refused.
    let fake = dir.join("fake.pdf");
    std::fs::write(&fake, b"%PDF-1.7 nothing").unwrap();
    assert!(s.execute("image", &json!({"path": fake.to_string_lossy()})).is_err());
    let e = s.execute("image", &json!({"path": file.to_string_lossy(), "page": 9})).unwrap_err();
    assert!(e.contains("1 pages, not a page 9"), "{e}");
    assert!(s.execute("image", &json!({"path": file.to_string_lossy(), "page": 0})).is_err());
}

#[test]
fn a_jpeg_is_kept_as_the_jpeg_it_came_in_as() {
    let dir = dir("jpeg");
    let mut out = Vec::new();
    let rgb: Vec<u8> = (0..64 * 32).flat_map(|_| [200u8, 40, 40]).collect();
    jpeg_encoder::Encoder::new(&mut out, 80).encode(&rgb, 64, 32, jpeg_encoder::ColorType::Rgb).unwrap();
    let path = dir.join("photo.jpg");
    std::fs::write(&path, &out).unwrap();
    let mut s = Session::new();
    let v = run(&mut s, "image", json!({"path": path.to_string_lossy()}));
    let picture = &s.model.images[v["picture"].as_str().unwrap()];
    assert!(picture.is_jpeg());
    assert_eq!(picture.file(), &out[..], "byte for byte");
    // Through a .bima and back, still the same JPEG.
    let bima = dir.join("a.bima").to_string_lossy().into_owned();
    run(&mut s, "export_assets", json!({"path": bima, "pictures": true}));
    let mut t = Session::new();
    run(&mut t, "import_assets", json!({"path": bima}));
    assert_eq!(t.model.images[v["picture"].as_str().unwrap()].file(), &out[..]);
}

/// A two-sheet PDF of this project's, in `dir`: its path.
fn two_sheets(dir: &std::path::Path) -> std::path::PathBuf {
    let mut a = Session::new();
    let one = run(&mut a, "sheet", json!({}))["id"].as_u64().unwrap();
    let two = run(&mut a, "sheet", json!({}))["id"].as_u64().unwrap();
    let file = dir.join("set.pdf");
    run(&mut a, "export", json!({"format": "pdf", "views": [one, two], "path": file}));
    file
}

#[test]
fn a_pdf_is_drawn_as_its_lines_not_a_picture_and_its_pages_are_listed() {
    let dir = dir("vector");
    let mut a = Session::new();
    let sheet = run(&mut a, "sheet", json!({}))["id"].as_u64().unwrap();
    let file = dir.join("one.pdf");
    run(&mut a, "export", json!({"format": "pdf", "view": sheet, "path": file}));
    let mut s = Session::new();
    let v = run(&mut s, "pdf_pages", json!({"path": file.to_string_lossy()}));
    assert_eq!(v["pages"].as_array().unwrap().len(), 1, "{v}");
    let id = run(&mut s, "image", json!({"path": file.to_string_lossy()}))["id"].as_u64().unwrap();
    let Some(crate::model::Element::Image(im)) = s.model.elements.get(id).cloned() else { panic!() };
    let items = s.model.pdfs[&im.picture].drawing().items.len();
    assert!(items > 4, "the title block's lines, as lines: {items}");
    // In the plan, lines and fills of its own, not one picture.
    let view = View { angle: 0.0, scale: 800.0 / im.width, cx: 0.0, cy: 0.0, width: 800, height: 800 };
    let d = render::draw(&s.model, LEVEL, view);
    let lines = d.prims.iter().filter(|p| matches!(p, render::Prim::Line { .. })).count();
    assert!(lines > 4, "{lines} lines");
    assert!(!d.prims.iter().any(|p| matches!(p, render::Prim::Image { .. })), "no picture of it");
    // Saved and opened, it is still drawn as lines.
    let path = dir.join("p.bimc").to_string_lossy().into_owned();
    run(&mut s, "save", json!({"path": path}));
    let mut t = Session::new();
    run(&mut t, "open", json!({"path": path}));
    assert_eq!(t.model.pdfs[&im.picture].drawing().items.len(), items);
}

#[test]
fn a_pdfs_pages_are_counted_and_any_of_them_placed() {
    let dir = dir("pages");
    let file = two_sheets(&dir);
    let mut s = Session::new();
    let v = run(&mut s, "pdf_pages", json!({"path": file.to_string_lossy()}));
    assert_eq!(v["pages"].as_array().unwrap().len(), 2, "{v}");
    let id = run(&mut s, "image", json!({"path": file.to_string_lossy(), "page": 2}))["id"].as_u64().unwrap();
    let Some(crate::model::Element::Image(im)) = s.model.elements.get(id) else { panic!() };
    assert_eq!((im.page, s.model.pdfs[&im.picture].page()), (Some(2), 2));
}

#[test]
fn an_image_drawn_in_front_covers_the_model_and_one_behind_does_not() {
    let dir = dir("front");
    let path = dir.join("a.png");
    picture(&path, 4, 4, RED, RED);
    let mut s = Session::new();
    run(&mut s, "floor", json!({"boundary": [[-3000, -3000], [3000, -3000], [3000, 3000], [-3000, 3000]]}));
    run(&mut s, "wall", json!({"points": [[-2000, 0], [2000, 0]], "thickness": 400}));
    let id = run(&mut s, "image", json!({"path": path.to_string_lossy(), "width": 2000}))["id"].as_u64().unwrap();
    let wall = colour_at(&s, P2(0.0, 0.0));
    assert_ne!(wall, Rgb(RED[0], RED[1], RED[2]), "behind, the wall's poché covers it");
    run(&mut s, "modify", json!({"id": id, "front": true}));
    assert_eq!(colour_at(&s, P2(0.0, 0.0)), Rgb(RED[0], RED[1], RED[2]), "in front, it covers the wall");
}

#[test]
fn an_image_mirrors_about_an_upright_or_level_line_and_resizes_by_its_width() {
    let dir = dir("mirror");
    let path = dir.join("a.png");
    picture(&path, 40, 20, RED, BLUE);
    let mut s = Session::new();
    let id = run(&mut s, "image", json!({"path": path.to_string_lossy(), "width": 4000}))["id"].as_u64().unwrap();
    run(&mut s, "mirror", json!({"ids": [id], "axis": [[0, -1000], [0, 1000]]}));
    assert_eq!(colour_at(&s, P2(-1000.0, 0.0)), Rgb(BLUE[0], BLUE[1], BLUE[2]), "flipped left to right");
    assert!(s.execute("mirror", &json!({"ids": [id], "axis": [[0, 0], [1000, 1000]]})).is_err(), "not about a slant");
    run(&mut s, "modify", json!({"id": id, "width": 8000}));
    assert_eq!(colour_at(&s, P2(3000.0, 0.0)), Rgb(RED[0], RED[1], RED[2]), "twice as wide, and still flipped");
    assert!(s.execute("modify", &json!({"id": id, "width": -5})).is_err());
}

#[test]
fn an_images_height_and_a_pdfs_scale_set_its_width() {
    let dir = dir("scale");
    let mut a = Session::new();
    let sheet = run(&mut a, "sheet", json!({}))["id"].as_u64().unwrap();
    let file = dir.join("one.pdf");
    run(&mut a, "export", json!({"format": "pdf", "view": sheet, "path": file}));
    let mut s = Session::new();
    let id = run(&mut s, "image", json!({"path": file.to_string_lossy()}))["id"].as_u64().unwrap();
    let shown = run(&mut s, "elements", json!({"category": "image"}))["elements"][0].clone();
    assert!(shown["paper"].as_str().is_some_and(|p| p.ends_with(" mm")), "{shown}");
    let paper = |s: &Session| {
        let Some(crate::model::Element::Image(im)) = s.model.elements.get(id) else { panic!() };
        (im.width, im.paper(&s.model).unwrap()[0])
    };
    run(&mut s, "modify", json!({"id": id, "scale": 50}));
    let (w, p) = paper(&s);
    assert!((w - 50.0 * p).abs() < 1e-6, "1 : 50");
    run(&mut s, "modify", json!({"id": id, "height": 1000}));
    let Some(crate::model::Element::Image(im)) = s.model.elements.get(id) else { panic!() };
    assert!((im.height(&s.model).unwrap() - 1000.0).abs() < 1e-6);
    assert!(s.execute("modify", &json!({"id": id, "scale": -1})).is_err());
}

/// A one-page PDF, 600 by 800 points, drawing `content` with fonts F1 (Verdana) and F2 (Helvetica), neither held in it.
fn hand_made_pdf(content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>"
            .to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len() + 1),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Verdana >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut at = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        at.push(pdf.len());
        pdf.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    let xref = pdf.len();
    pdf.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for a in at {
        pdf.extend(format!("{a:010} 00000 n \n").bytes());
    }
    pdf.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).bytes());
    pdf
}

#[test]
fn a_pdfs_frame_filled_even_odd_keeps_its_opening_and_a_font_it_doesnt_hold_is_named() {
    let dir = dir("holes");
    let file = dir.join("frame.pdf");
    // Two squares wound alike, filled even-odd: a frame. Text in Verdana, which isn't held and isn't a standard family, and in
    // Helvetica, which is.
    let content = "0 0 0 rg 100 100 400 400 re 200 200 200 200 re f* BT /F1 24 Tf 100 600 Td (Hi) Tj ET BT /F2 24 Tf 100 650 Td (Hi) Tj ET";
    std::fs::write(&file, hand_made_pdf(content)).unwrap();
    let mut s = Session::new();
    // 600 points across as 6 m: 10 mm a point, the page's top left at (-3000, 4000).
    let v = run(&mut s, "image", json!({"path": file.to_string_lossy(), "width": 6000}));
    assert_eq!(v["missing_fonts"], json!(["Verdana"]), "{v}");
    let id = v["id"].as_u64().unwrap();
    let e = run(&mut s, "elements", json!({"category": "image"}));
    let row = e["elements"].as_array().unwrap().iter().find(|r| r["id"] == json!(id)).cloned().unwrap();
    assert_eq!(row["missing_fonts"], json!("Verdana"), "{row}");
    // The opening, (300, 300) on the page, is the paper's; the frame round it, (150, 300), is ink.
    let white = colour_at(&s, P2(0.0, -1000.0));
    assert!(white.0 > 240 && white.1 > 240 && white.2 > 240, "the opening stays open: {white:?}");
    let ink = colour_at(&s, P2(-1500.0, -1000.0));
    assert!(ink.0 < 60 && ink.1 < 60 && ink.2 < 60, "the frame is filled: {ink:?}");
    // In the plan, the frame is one fill of two rings, what the window fills by the non-zero rule.
    let view = View { angle: 0.0, scale: 0.1, cx: 0.0, cy: 0.0, width: 800, height: 800 };
    let d = render::draw(&s.model, LEVEL, view);
    let mine: Vec<_> = d.prims.iter().zip(&d.owners).zip(&d.parts).filter(|((_, o), _)| **o == Some(id)).collect();
    assert!(!mine.is_empty() && mine.iter().all(|(_, part)| **part == render::Part::Picture), "a picture's own part");
    assert!(mine.iter().any(|((p, _), _)| matches!(p, render::Prim::Fill { rings, .. } if rings.len() == 2)), "the frame");
}

#[test]
fn rings_filled_even_odd_are_wound_for_the_non_zero_rule() {
    let square = |a: f32, b: f32| vec![[a, a], [b, a], [b, b], [a, b]];
    let area = |r: &[[f32; 2]]| (0..r.len()).map(|i| r[i][0] * r[(i + 1) % r.len()][1] - r[(i + 1) % r.len()][0] * r[i][1]).sum::<f32>();
    // A square, a square inside it and one inside that, all wound alike.
    let mut rings = vec![square(0.0, 30.0), square(5.0, 25.0), square(10.0, 20.0)];
    crate::pdf_in::wind_even_odd(&mut rings);
    let signs: Vec<bool> = rings.iter().map(|r| area(r) > 0.0).collect();
    assert_eq!(signs, [true, false, true], "out, opening, island");
}

#[test]
fn a_fonts_family_is_read_from_its_postscript_name_and_found_on_the_computer() {
    use crate::pdf_in::{family_of, system_font};
    use hayro::hayro_interpret::font::{FallbackFontQuery, FontQuery, StandardFont};
    assert_eq!(family_of("ArialMT"), "Arial");
    assert_eq!(family_of("ABCDEF+TimesNewRomanPS-BoldMT"), "Times New Roman");
    assert_eq!(family_of("Calibri,Bold"), "Calibri");
    assert_eq!(family_of("DejaVuSans-Oblique"), "Deja Vu Sans");
    // A computer with IBM Plex Mono alone: a CID font named for it is drawn in it, one named for a font it hasn't isn't, and
    // nor is Courier, whose stand-ins it isn't.
    let dir = dir("fonts");
    std::fs::write(dir.join("Mono.ttf"), crate::text::PLEX_MONO).unwrap();
    let index = crate::text::system::scan(&[dir]);
    let asked = |name: &str| FontQuery::Fallback(FallbackFontQuery { post_script_name: Some(name.into()), ..Default::default() });
    assert!(system_font(&index, &asked("IBMPlexMono-Bold")).is_some(), "found by its name, spaced or not");
    assert!(system_font(&index, &asked("NoSuchFont")).is_none());
    assert!(system_font(&index, &FontQuery::Standard(StandardFont::Courier)).is_none());
}

#[test]
fn a_pdf_that_snaps_is_snapped_to_at_its_lines_ends_and_middles_but_not_its_letters() {
    use crate::snap::{self, Kind, Reach, Snaps};
    let dir = dir("snaps");
    let file = dir.join("line.pdf");
    // A line across the page, 700 points up, and a word in Helvetica under it.
    std::fs::write(&file, hand_made_pdf("0 0 0 RG 1 w 100 700 m 400 700 l S BT /F2 24 Tf 100 600 Td (Hi) Tj ET")).unwrap();
    let mut s = Session::new();
    // 10 mm a point, the page's top left at (-3000, 4000): the line runs from (-2000, 3000) to (1000, 3000).
    let id = run(&mut s, "image", json!({"path": file.to_string_lossy(), "width": 6000}))["id"].as_u64().unwrap();
    let reach = Reach { point: 400.0, line: 120.0 };
    let at = |s: &Session, q: P2| snap::snap(&s.model, LEVEL, q, reach, &[], false, &Snaps::default());
    assert_ne!(at(&s, P2(-1950.0, 2960.0)).source, Some(id), "it doesn't snap until asked");
    run(&mut s, "modify", json!({"id": id, "snaps": true}));
    let end = at(&s, P2(-1950.0, 2960.0));
    assert_eq!((end.at, end.kind, end.source), (P2(-2000.0, 3000.0), Kind::Endpoint, Some(id)), "{end:?}");
    let middle = at(&s, P2(-480.0, 2970.0));
    assert_eq!((middle.at, middle.kind), (P2(-500.0, 3000.0), Kind::Midpoint), "{middle:?}");
    // The word's letters, 2000 to 2170 up and 900 below the line: nothing of them is snapped to.
    assert_ne!(at(&s, P2(-1990.0, 2100.0)).source, Some(id), "a letter isn't snapped to");
    // Placed snapping from the start.
    let two = run(&mut s, "image", json!({"path": file.to_string_lossy(), "width": 6000, "at": [20000, 0], "snaps": true}));
    let Some(crate::model::Element::Image(im)) = s.model.elements.get(two["id"].as_u64().unwrap()) else { panic!() };
    assert!(im.snaps);
}

#[test]
fn a_pdfs_pages_are_drawn_small_one_by_one_until_asked_to_stop() {
    let dir = dir("thumbs");
    let bytes = std::fs::read(two_sheets(&dir)).unwrap();
    let mut got = Vec::new();
    crate::pdf_in::thumbnails(bytes.clone(), 64, |n, w, h, rgba| {
        got.push((n, w.max(h), rgba.len() == (w * h * 4) as usize));
        true
    })
    .unwrap();
    assert_eq!(got, [(1, 64, true), (2, 64, true)], "each page, 64 px on its longer side");
    let mut first = 0;
    crate::pdf_in::thumbnails(bytes, 64, |_, _, _, _| {
        first += 1;
        false
    })
    .unwrap();
    assert_eq!(first, 1, "stopped after the first");
    assert!(crate::pdf_in::thumbnails(b"not a pdf".to_vec(), 64, |_, _, _, _| true).is_err());
}

// ---------- an orthophoto or a scanned map, by its world file ----------

/// The invented site's place on its grid, metres: on the central meridian of UTM 32N, at 45 degrees north.
const EAST: f64 = 500_000.0;
const NORTH: f64 = 4_982_950.0;
const GREY: [u8; 3] = [150, 150, 150];
const YELLOW: [u8; 3] = [230, 210, 20];

/// A project on `georeference`.
fn placed(georeference: Value) -> Session {
    let mut s = Session::new();
    run(&mut s, "georeference", georeference);
    s
}

/// One on RDN2008's UTM zone 32, its origin at the invented site.
fn on_map() -> Session {
    placed(json!({"crs": "EPSG:7791", "eastings": EAST * 1000.0, "northings": NORTH * 1000.0}))
}

/// The error a command is refused with, the model as it was.
fn fails(s: &mut Session, p: Value) -> String {
    let before = s.model.to_json().unwrap();
    match s.execute("image", &p) {
        Ok(v) => panic!("image {p} was taken: {v}"),
        Err(e) => {
            assert!(s.model.to_json().unwrap() == before, "image {p} changed the model");
            e
        }
    }
}

/// The pixels of an orthophoto `w` by `h`: grey, its corner pixels red, blue, green and yellow round from the upper left.
fn ortho(w: usize, h: usize) -> Vec<u8> {
    let corner = |x: usize, y: usize| match (x, y) {
        (0, 0) => RED,
        (x, 0) if x + 1 == w => BLUE,
        (x, y) if x + 1 == w && y + 1 == h => GREEN,
        (0, y) if y + 1 == h => YELLOW,
        _ => GREY,
    };
    (0..h).flat_map(|y| (0..w).flat_map(move |x| corner(x, y))).collect()
}

fn png(w: usize, h: usize) -> Vec<u8> {
    let rgba = ortho(w, h).chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    tiny_skia::Pixmap::from_vec(rgba, tiny_skia::IntSize::from_wh(w as u32, h as u32).unwrap()).unwrap().encode_png().unwrap()
}

fn jpeg(w: usize, h: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = jpeg_encoder::Encoder::new(&mut out, 100);
    e.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
    e.encode(&ortho(w, h), w as u16, h as u16, jpeg_encoder::ColorType::Rgb).unwrap();
    out
}

/// A world file of square pixels `size` across, the centre of the upper left one at `x`, `y`.
fn world(size: f64, x: f64, y: f64) -> String {
    format!("{size}\n0.0\n0.0\n-{size}\n{x}\n{y}\n")
}

/// The files of `test` alone in a folder of its own: the path of the first.
fn files(test: &str, files: &[(&str, &[u8])]) -> String {
    let dir = dir(&format!("world-{test}"));
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    dir.join(files[0].0).to_string_lossy().into_owned()
}

fn shared(path: &str) -> Value {
    json!({"path": path, "position": "shared", "crs": "EPSG:7791"})
}

fn numbers(v: &Value) -> Vec<f64> {
    match v {
        Value::Array(a) => a.iter().flat_map(numbers).collect(),
        v => vec![v.as_f64().unwrap()],
    }
}

fn close(v: &Value, want: &[f64]) {
    let got = numbers(v);
    assert!(got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.01), "{got:?} against {want:?}");
}

fn notes(v: &Value) -> String {
    v["notes"].as_array().map_or(String::new(), |a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"))
}

/// Whether the plan has the four corner pixels of an [`ortho`] over `lo` to `hi`, mm, each `pixel` across, and nothing outside.
fn corners_lie(s: &Session, lo: P2, hi: P2, pixel: f64) {
    let in_by = pixel / 5.0;
    for (corner, dx, dy, colour) in
        [(P2(lo.0, hi.1), 1.0, -1.0, RED), (hi, -1.0, -1.0, BLUE), (P2(hi.0, lo.1), -1.0, 1.0, GREEN), (lo, 1.0, 1.0, YELLOW)]
    {
        let at = |x: f64, y: f64| colour_at(s, P2(corner.0 + dx * x, corner.1 + dy * y));
        let near = |a: Rgb, b: [u8; 3]| [(a.0, b[0]), (a.1, b[1]), (a.2, b[2])].iter().all(|(a, b)| a.abs_diff(*b) <= 12);
        assert!(near(at(in_by, in_by), colour), "{colour:?} inside {corner:?}: {:?}", at(in_by, in_by));
        assert!(near(at(pixel * 0.8, pixel * 0.8), colour), "{colour:?} is a whole pixel: {:?}", at(pixel * 0.8, pixel * 0.8));
        assert_eq!(at(-in_by, in_by), Rgb(255, 255, 255), "left or right of {corner:?}");
        assert_eq!(at(in_by, -in_by), Rgb(255, 255, 255), "over or under {corner:?}");
    }
}

#[test]
fn an_orthophoto_lies_where_its_world_file_puts_it() {
    // Pixels of half a metre, the upper left one's centre at (10.25, 24.75): the picture's corner is at (10, 25).
    let w = world(0.5, EAST + 10.25, NORTH + 24.75);
    let photo = png(40, 30);
    let path = files("corners", &[("site.png", &photo), ("site.pgw", w.as_bytes())]);
    let mut s = on_map();
    let v = run(&mut s, "image", shared(&path));
    corners_lie(&s, P2(10_000.0, 10_000.0), P2(30_000.0, 25_000.0), 500.0);
    close(&json!([v["width"], v["height"]]), &[20_000.0, 15_000.0]);
    close(&v["extents"], &[10_000.0, 10_000.0, 30_000.0, 25_000.0]);
    let m = &v["map"];
    assert_eq!(m["file_crs"], json!({"code": 7791, "name": "RDN2008 / UTM zone 32N"}), "{v}");
    assert_eq!((&m["site_crs"], &m["converted"], &m["world_file"]), (&m["file_crs"], &json!(false), &json!("site.pgw")), "{v}");
    assert_eq!((&m["pixels"], &v["size"], notes(&v).as_str()), (&json!([40, 30]), &json!([40, 30]), ""), "{v}");
    close(&m["extents"], &[EAST + 10.0, NORTH + 10.0, EAST + 30.0, NORTH + 25.0]);
    // One undo takes it back, and the picture it was with it.
    run(&mut s, "undo", json!({}));
    assert!(!s.model.images.contains_key(v["picture"].as_str().unwrap()) && s.model.elements.get(v["id"].as_u64().unwrap()).is_none());
    // A JPEG, with the file's system in its .prj and none given.
    let photo = jpeg(40, 30);
    let prj = crate::crs::wkt(7791).unwrap();
    let path = files("jpeg", &[("site.jpg", &photo), ("site.jgw", w.as_bytes()), ("site.prj", prj.as_bytes())]);
    let v = run(&mut s, "image", json!({"path": path, "position": "shared"}));
    corners_lie(&s, P2(10_000.0, 10_000.0), P2(30_000.0, 25_000.0), 500.0);
    assert_eq!((&v["map"]["file_crs"]["code"], &v["map"]["world_file"]), (&json!(7791), &json!("site.jgw")), "{v}");
}

#[test]
fn an_orthophoto_lies_with_a_map_layer_of_the_same_place() {
    let w = world(0.5, EAST + 10.25, NORTH + 24.75);
    let path = files("layer", &[("site.png", &png(40, 30)), ("site.pgw", w.as_bytes())]);
    let (x0, y0, x1, y1) = (EAST + 10.0, NORTH + 10.0, EAST + 30.0, NORTH + 25.0);
    let map = json!({"type": "Feature", "properties": {}, "crs": {"type": "name", "properties": {"name": "EPSG:7791"}},
        "geometry": {"type": "Polygon", "coordinates": [[[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]]}});
    let drawing = std::path::Path::new(&path).with_file_name("frame.geojson");
    std::fs::write(&drawing, map.to_string()).unwrap();
    // The grid's scale shrinks both alike.
    for scale in [1.0, 0.9996, 1.25] {
        let mut s = placed(json!({"crs": "EPSG:7791", "eastings": EAST * 1000.0, "northings": NORTH * 1000.0, "scale": scale}));
        let v = run(&mut s, "image", shared(&path));
        let d = run(&mut s, "import_cad", json!({"path": drawing.to_string_lossy()}));
        close(&v["extents"], &numbers(&d["extents"]));
        close(&v["width"], &[20_000.0 / scale]);
    }
}

#[test]
fn an_orthophoto_in_a_plan_turned_on_the_paper_is_refused_and_one_for_the_level_says_so() {
    let path = files("turned-plan", &[("site.png", &png(40, 30)), ("site.pgw", world(0.5, EAST + 10.25, NORTH + 24.75).as_bytes())]);
    let mut s = on_map();
    let level = s.model.levels()[0].0;
    let wing = run(&mut s, "scope_box", json!({"min": [0, 0], "max": [10000, 8000], "name": "Wing A"}))["id"].clone();
    let plan = run(&mut s, "duplicate_view", json!({"view": level, "name": "Wing A plan"}))["id"].clone();
    run(&mut s, "modify", json!({"ids": [&plan], "scope_box": &wing}));
    let mut there = shared(&path);
    there["view"] = plan.clone();

    // A box that stands straight turns nothing.
    for p in [&there, &shared(&path)] {
        assert!(!notes(&run(&mut s, "image", p.clone())).contains("turned on the paper"));
    }
    run(&mut s, "rotate", json!({"ids": [&wing], "angle": 30, "about": [5000, 4000]}));
    let e = fails(&mut s, there);
    assert!(e.contains("`Wing A plan` is turned on the paper") && e.contains("scope box"), "{e}");
    // The level's own plan is straight: the picture comes in, and the reply names the plan it doesn't lie true in.
    let v = run(&mut s, "image", shared(&path));
    assert!(notes(&v).contains("`Wing A plan`") && notes(&v).contains("turned on the paper"), "{v}");
    // One placed by hand is taken there as before.
    run(&mut s, "image", json!({"path": path, "view": plan}));

    // A plan that true north turns, on a turned site, has no scope box to blame: it is the site that is refused.
    let mut s = placed(json!({"crs": "EPSG:7791", "eastings": EAST * 1000.0, "northings": NORTH * 1000.0, "rotation": 30}));
    let level = s.model.levels()[0].0;
    let plan = run(&mut s, "duplicate_view", json!({"view": level, "name": "North"}))["id"].clone();
    run(&mut s, "graphics", json!({"view": &plan, "orientation": "true_north"}));
    let mut there = shared(&path);
    there["view"] = plan;
    let e = fails(&mut s, there);
    assert!(!e.contains("scope box") && e.contains("30"), "{e}");
}

#[test]
fn an_orthophoto_shrunk_on_import_keeps_its_true_width() {
    let mut s = on_map();
    // Halved twice: each pixel kept is 4 by 4 of the file's.
    let path = files("shrunk", &[("a.png", &png(9000, 60)), ("a.pgw", world(0.1, EAST + 0.05, NORTH - 0.05).as_bytes())]);
    let v = run(&mut s, "image", shared(&path));
    assert_eq!((&v["size"], &v["map"]["pixels"]), (&json!([2250, 15]), &json!([9000, 60])), "{v}");
    close(&json!([v["width"], v["height"]]), &[900_000.0, 6000.0]);
    close(&v["extents"], &[0.0, -6000.0, 900_000.0, 0.0]);
    assert!(notes(&v).contains("9000 by 60 px") && notes(&v).contains("2250 by 15"), "{v}");
    // Sides that don't halve evenly lose their last columns and rows, and what is left stays at its place and size.
    let path = files("odd", &[("a.png", &png(8195, 67)), ("a.pgw", world(0.1, EAST + 0.05, NORTH - 0.05).as_bytes())]);
    let v = run(&mut s, "image", shared(&path));
    assert_eq!((&v["size"], &v["map"]["pixels"]), (&json!([2048, 16]), &json!([8195, 67])), "{v}");
    close(&json!([v["width"], v["height"]]), &[819_200.0, 6400.0]);
    close(&v["extents"], &[0.0, -6400.0, 819_200.0, 0.0]);
    assert!(notes(&v).contains("3 px at its right and 3 at its foot"), "{v}");
    // One with nothing left across once halved can't be kept true.
    let path = files("thin", &[("a.png", &png(9000, 2)), ("a.pgw", world(0.1, EAST, NORTH).as_bytes())]);
    let e = fails(&mut s, shared(&path));
    assert!(e.contains("9000 by 2 px") && e.contains("clip it"), "{e}");
}

#[test]
fn a_world_file_is_in_its_map_systems_unit() {
    // New York's Long Island zone, in US survey feet.
    let foot = 1200.0 / 3937.0;
    let mut s = placed(json!({"crs": "EPSG:2263", "eastings": 980_000.0 * foot * 1000.0, "northings": 200_000.0 * foot * 1000.0}));
    let w = world(2.0, 980_011.0, 200_099.0);
    let path = files("feet", &[("a.png", &png(40, 30)), ("a.pgw", w.as_bytes())]);
    let v = run(&mut s, "image", json!({"path": path, "position": "shared", "crs": 2263}));
    let mm = |feet: f64| feet * foot * 1000.0;
    close(&v["extents"], &[mm(10.0), mm(40.0), mm(90.0), mm(100.0)]);
    close(&v["map"]["extents"], &[980_010.0, 200_040.0, 980_090.0, 200_100.0]);
}

#[test]
fn a_world_file_is_found_by_any_of_its_names() {
    let w = world(0.5, EAST + 10.25, NORTH + 24.75);
    for (photo, side) in [
        ("a.png", "a.pgw"),
        ("a.png", "a.pngw"),
        ("a.png", "a.wld"),
        ("a.PNG", "a.PGW"),
        ("a.png", "a.PgW"),
        ("a.jpg", "a.jgw"),
        ("a.jpg", "a.jpgw"),
        ("a.jpeg", "a.jpegw"),
        ("a.JPG", "a.wld"),
        ("a.Jpeg", "a.JGW"),
    ] {
        let bytes = if photo.to_lowercase().ends_with("png") { png(40, 30) } else { jpeg(40, 30) };
        let v = run(&mut on_map(), "image", shared(&files("names", &[(photo, &bytes), (side, w.as_bytes())])));
        assert_eq!(v["map"]["world_file"].as_str().map(str::to_lowercase), Some(side.to_lowercase()), "{v}");
        close(&v["extents"], &[10_000.0, 10_000.0, 30_000.0, 25_000.0]);
    }
    // Another picture's isn't its own, nor is one of the other kind.
    let mut s = on_map();
    for side in ["b.pgw", "a.jgw", "a.txt"] {
        let e = fails(&mut s, shared(&files("other", &[("a.png", &png(4, 3)), (side, w.as_bytes())])));
        assert!(e.contains("a.png") && e.contains("no world file beside it") && e.contains(".pgw"), "{e}");
    }
    // Two that say the same are one; two that don't leave it to choose.
    let moved = world(0.5, EAST, NORTH);
    let path = files("two", &[("a.png", &png(4, 3)), ("a.pgw", w.as_bytes()), ("a.wld", w.replace('\n', "\r\n").as_bytes())]);
    run(&mut s, "image", shared(&path));
    let e = fails(&mut s, shared(&files("two", &[("a.png", &png(4, 3)), ("a.pgw", w.as_bytes()), ("a.wld", moved.as_bytes())])));
    assert!(e.contains("a.pgw") && e.contains("a.wld") && e.contains("don't agree"), "{e}");
    // So for two whose names differ only in their case, where the file system keeps both.
    for (photo, other) in [("a.png", "a.PGW"), ("a.png", "a.Pgw"), ("a.PNG", "a.PGW")] {
        let path = files("case", &[(photo, &png(4, 3)), ("a.pgw", w.as_bytes()), (other, w.as_bytes())]);
        run(&mut s, "image", shared(&path));
        let path = files("case", &[(photo, &png(4, 3)), ("a.pgw", w.as_bytes()), (other, moved.as_bytes())]);
        if std::fs::read_to_string(std::path::Path::new(&path).with_file_name("a.pgw")).unwrap() == w {
            let e = fails(&mut s, shared(&path));
            assert!(e.contains("a.pgw") && e.contains(other) && e.contains("don't agree"), "{e}");
        }
    }
}

#[test]
fn a_picture_that_would_have_to_be_turned_or_stretched_is_refused() {
    let photo = png(40, 30);
    let mut s = on_map();
    let mut refused = |world: &str, want: &[&str]| {
        let e = fails(&mut s, shared(&files("bent", &[("a.png", &photo), ("a.pgw", world.as_bytes())])));
        for w in want {
            assert!(e.contains(w), "{w}: {e}");
        }
    };
    let at = format!("{EAST}\n{NORTH}\n");
    refused(&format!("0.5\n0.1\n0.1\n-0.5\n{at}"), &["a.pgw turns", "holds no angle", "GIS program"]);
    refused(&format!("0\n0.5\n0.5\n0\n{at}"), &["a.pgw turns"]);
    refused(&format!("0.5\n0\n0\n-0.6\n{at}"), &["0.5", "0.6", "square", "GIS program"]);
    refused(&format!("0.5\n0\n0\n0.5\n{at}"), &["mirrors", "GIS program"]);
    refused(&format!("-0.5\n0\n0\n-0.5\n{at}"), &["mirrors"]);
    // What moves no corner by a tenth of a pixel is the last digits of whoever wrote it.
    let v = run(
        &mut s,
        "image",
        shared(&files("bent", &[("a.png", &photo), ("a.pgw", format!("0.5000001\n1e-9\n-0.0\n-0.4999999\n{at}").as_bytes())])),
    );
    close(&v["height"], &[15_000.0]);
}

#[test]
fn a_turned_site_and_another_map_system_are_refused() {
    let w = world(0.5, EAST + 10.25, NORTH + 24.75);
    let path = files("systems", &[("a.png", &png(40, 30)), ("a.pgw", w.as_bytes())]);
    let turned =
        |angle: f64| placed(json!({"crs": "EPSG:7791", "eastings": EAST * 1000.0, "northings": NORTH * 1000.0, "rotation": angle}));
    for angle in [12.5, -0.5, 90.0, 180.0] {
        let e = fails(&mut turned(angle), shared(&path));
        assert!(e.contains("turned") && e.contains("holds no angle") && e.contains(&format!("{angle}")), "{e}");
    }
    run(&mut turned(360.0), "image", shared(&path));

    let mut s = on_map();
    let at = |crs: Value| json!({"path": path, "position": "shared", "crs": crs});
    // Another zone and degrees are refused, naming both; the same grid by another name comes in, and says so.
    let e = fails(&mut s, at(json!("EPSG:7792")));
    assert!(e.contains("EPSG:7792") && e.contains("EPSG:7791") && e.contains("GIS program"), "{e}");
    let e = fails(&mut s, at(json!(4326)));
    assert!(e.contains("EPSG:4326") && e.contains("EPSG:7791") && e.contains("never warped"), "{e}");
    let v = run(&mut s, "image", at(json!("EPSG:32632")));
    assert!(notes(&v).contains("one grid on two frames") && v["map"]["file_crs"]["code"] == 32632, "{v}");
    for (crs, want) in
        [(json!("EPSG:1"), "isn't a CRS"), (json!("UTM 32"), "`crs` is the EPSG code"), (json!([]), "`crs` is the EPSG code")]
    {
        let e = fails(&mut s, at(crs));
        assert!(e.contains(want), "{e}");
    }
    // None given and no .prj, or one that can't be told: asked for. A `crs` given wins over the .prj, and says so.
    let e = fails(&mut s, json!({"path": path, "position": "shared"}));
    assert!(e.contains("no .prj beside it") && e.contains("give `crs`"), "{e}");
    let prj = crate::crs::wkt(7792).unwrap();
    let with = |prj: &str| files("prj", &[("a.png", &png(40, 30)), ("a.pgw", w.as_bytes()), ("a.PRJ", prj.as_bytes())]);
    let e = fails(&mut s, json!({"path": with(prj), "position": "shared"}));
    assert!(e.contains("EPSG:7792"), "{e}");
    let e = fails(&mut s, json!({"path": with("PROJCS[\"Town grid\"]"), "position": "shared"}));
    assert!(e.contains("Town grid") && e.contains("give `crs`"), "{e}");
    let v = run(&mut s, "image", shared(&with(prj)));
    assert!(notes(&v).contains("EPSG:7792") && notes(&v).contains("the `crs` given"), "{v}");
    let v = run(&mut s, "image", shared(&with("PROJCS[\"Town grid\"]")));
    assert!(notes(&v).contains("Town grid") && notes(&v).contains("the `crs` given"), "{v}");

    // A project with no map system is told how to set one, and one that counts west and south takes none yet.
    let e = fails(&mut Session::new(), shared(&path));
    assert!(e.contains("`location") && e.contains("EPSG:7791"), "{e}");
    let mut lo = placed(json!({"crs": "EPSG:2053", "eastings": 0, "northings": 0}));
    let e = fails(&mut lo, json!({"path": path, "position": "shared", "crs": 2053}));
    assert!(e.contains("west and south"), "{e}");
}

#[test]
fn what_an_orthophoto_does_not_take_is_refused() {
    let w = world(0.5, EAST + 10.25, NORTH + 24.75);
    let path = files("params", &[("a.png", &png(40, 30)), ("a.pgw", w.as_bytes()), ("a.pdf", b"%PDF"), ("a.tif", b"II*")]);
    let mut s = on_map();
    for (key, value, want) in [
        ("at", json!([0, 0]), "world file"),
        ("width", json!(5000), "world file"),
        ("link", json!(true), "can't be linked"),
        ("page", json!(1), "PDF"),
        ("snaps", json!(true), "PDF"),
        ("source", json!("a town"), "keeps no"),
        ("licence", json!("CC0"), "keeps no"),
        ("date", json!("2026"), "keeps no"),
        ("angle", json!(5), "isn't one of its parameters"),
        ("position", json!("center"), "`position` is shared"),
        ("position", json!(5), "`position`"),
    ] {
        let mut p = shared(&path);
        p[key] = value;
        let e = fails(&mut s, p);
        assert!(e.contains(key) && e.contains(want), "{key}: {e}");
    }
    for ext in ["pdf", "tif"] {
        let e = fails(&mut s, shared(&path.replace("a.png", &format!("a.{ext}"))));
        assert!(e.contains("PNG or a JPEG"), "{e}");
    }
    // What says nothing is as if it weren't there, and the rest is as ever.
    let v = run(
        &mut s,
        "image",
        json!({"path": path, "position": "shared", "crs": 7791, "at": null, "width": null, "link": null, "front": true, "name": "Site", "level": LEVEL}),
    );
    let picture = v["picture"].as_str().unwrap().to_string();
    assert_eq!(s.model.images[&picture].name(), "Site.png");
    let mut p = shared(&path);
    (p["link"], p["snaps"]) = (json!(false), json!(false));
    close(&run(&mut s, "image", p)["extents"], &[10_000.0, 10_000.0, 30_000.0, 25_000.0]);
    let e = fails(&mut s, json!({"picture": picture, "position": "shared", "crs": 7791}));
    assert!(e.contains("`picture`") && e.contains("`path`"), "{e}");
    // Without `position` nothing is read of the world file.
    let v = run(&mut s, "image", json!({"path": path, "position": null}));
    assert_eq!((&v["width"], &v["map"], &v["extents"]), (&json!(400.0), &Value::Null, &Value::Null), "{v}");
}

#[test]
fn hostile_world_files_are_refused_with_a_reason() {
    let photo = png(40, 30);
    let mut s = on_map();
    let ok = world(0.5, EAST, NORTH);
    let long = format!("{ok}{}", " \n".repeat(100_000));
    let extra = format!("{ok}7\n");
    for (text, want) in [
        ("", "six"),
        ("0.5\n0\n0\n-0.5\n500000\n", "six"),
        (extra.as_str(), "six"),
        (long.as_str(), "six"),
        ("0.5\n0\nsecret\n-0.5\n500000\n4982950", "line 3"),
        ("0,5\n0\n0\n-0,5\n500000\n4982950", "line 1"),
        ("NaN\n0\n0\n-0.5\n500000\n4982950", "line 1"),
        ("0.5\n0\n0\n-inf\n500000\n4982950", "line 4"),
        ("0.5\n0\n0\n-0.5\n1e999\n4982950", "line 5"),
        ("0\n0\n0\n0\n500000\n4982950", "no size"),
        ("0.5\n0\n0\n0\n500000\n4982950", "no size"),
        ("1e300\n0\n0\n-1e300\n500000\n4982950", "10 km"),
        ("1000\n0\n0\n-1000\n500000\n4982950", "10 km"),
        ("1e-300\n0\n0\n-1e-300\n500000\n4982950", "no size"),
        ("0.5\n0\n0\n-0.5\n1e300\n4982950", "past"),
        ("0.5\n0\n0\n-0.5\n500000\n-1e308", "past"),
        ("0.5\n0\n0\n-0.5\n500000\n0", "past what a model holds"),
        ("0.5\n1e308\n1e308\n-0.5\n500000\n4982950", "turns"),
    ] {
        let e = fails(&mut s, shared(&files("hostile", &[("a.png", &photo), ("a.pgw", text.as_bytes())])));
        assert!(e.contains(want) && e.len() < 600, "{text:.60?} wants {want}: {e}");
        assert!(!e.contains("secret"), "an error never says what a file holds: {e}");
    }
    let e = fails(&mut s, shared(&files("hostile", &[("a.png", &photo), ("a.pgw", &[0xff, 0xfe, 0, 10, 200])])));
    assert!(e.contains("a.pgw"), "{e}");
    // A mark at its head and spaces are no harm.
    let text = format!("\u{feff}  5.0E-1 \r\n0\r\n0\r\n -.5\r\n+{EAST}\r\n{NORTH}\r\n\r\n");
    let v = run(&mut s, "image", shared(&files("hostile", &[("a.png", &photo), ("a.pgw", text.as_bytes())])));
    close(&v["width"], &[20_000.0]);
    // A picture that isn't one, beside a good world file.
    for bytes in [&b"not a picture"[..], &photo[..40], &[]] {
        let e = fails(&mut s, shared(&files("hostile", &[("a.png", bytes), ("a.pgw", ok.as_bytes())])));
        assert!(e.contains("a.png"), "{e}");
    }
}

/// `photo`, a JPEG, with an orientation tag in its Exif: `big`, the most significant byte first.
fn tagged(photo: &[u8], orientation: u8, big: bool) -> Vec<u8> {
    let tiff: Vec<u8> = if big {
        [&b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0"[..], &[orientation], b"\0\0\0\0\0\0"].concat()
    } else {
        [&b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0"[..], &[orientation], b"\0\0\0\0\0\0\0"].concat()
    };
    let segment = [&b"Exif\0\0"[..], &tiff].concat();
    let length = (segment.len() as u16 + 2).to_be_bytes();
    [&photo[..2], &[0xff, 0xe1], &length, &segment, &photo[2..]].concat()
}

#[test]
fn a_jpeg_to_be_shown_turned_lies_as_its_pixels_are_stored() {
    let w = world(0.5, EAST + 10.25, NORTH + 24.75);
    for (orientation, big, says) in
        [(1, true, false), (6, true, true), (3, false, true), (8, false, true), (0, true, false), (9, false, false)]
    {
        let photo = tagged(&jpeg(40, 30), orientation, big);
        let mut s = on_map();
        let v = run(&mut s, "image", shared(&files("tag", &[("a.jpg", &photo), ("a.jgw", w.as_bytes())])));
        close(&v["extents"], &[10_000.0, 10_000.0, 30_000.0, 25_000.0]);
        corners_lie(&s, P2(10_000.0, 10_000.0), P2(30_000.0, 25_000.0), 500.0);
        assert_eq!(notes(&v).contains("orientation tag"), says, "{orientation}: {v}");
    }
}

#[test]
fn a_world_file_is_read_only_where_the_picture_may_be() {
    use crate::central::{Replica, folder::Folder};
    let w = world(0.5, EAST + 10.25, NORTH + 24.75);
    let path = files("where", &[("a.png", &png(40, 30)), ("a.pgw", w.as_bytes())]);
    // A central folder's import copies the one file it is given.
    let root = tempfile::tempdir().unwrap();
    let folder = Folder::create_at(root.path(), (*on_map().model).clone()).unwrap();
    let mut replica = Replica::join_folder(&folder, "author").unwrap();
    let e = replica.run("image", &shared(&path)).unwrap_err();
    assert!(e.contains("central folder") && e.contains("world file") && e.contains("`at`"), "{e}");
    replica.run("image", &json!({"path": path})).unwrap();
    // The parameters name a file as they always did, for a plugin's permission, a guest and the assistant.
    let command = crate::engine::find("image").unwrap();
    assert_eq!(crate::engine::touches_files(command, &shared(&path)), Some(crate::engine::Files::Read));
    let mut s = on_map();
    let e = s.script_dry_run(&format!("image {}", shared(&path))).unwrap_err();
    assert!(format!("{e:?}").contains("dry run"), "{e:?}");
}
