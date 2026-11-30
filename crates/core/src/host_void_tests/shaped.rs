//! OS1: three opening families whose sections change between the faces of their host wall.

use super::{ifc, run, wall_filled_at, wall_with};
use crate::engine::Session;
use crate::geom::P2;
use crate::ifc_geometry_tests::volume;
use crate::model::{Element, Id};
use crate::render::{self, Drawing, POCHE, Prim, View};
use crate::view3d::{P3, Solid};
use serde_json::{Value, json};

mod graphics;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Shape {
    Splayed,
    HalfSplayed,
    ArchToRect,
}
pub(crate) const SHAPES: [Shape; 3] = [Shape::Splayed, Shape::HalfSplayed, Shape::ArchToRect];

fn line(a: [i32; 2], b: [i32; 2]) -> Value {
    json!({"start": a, "end": b})
}

fn rect(half_width: i32, bottom: i32, top: i32) -> Vec<Value> {
    let (left, right) = (-half_width, half_width);
    vec![
        line([left, bottom], [right, bottom]),
        line([right, bottom], [right, top]),
        line([right, top], [left, top]),
        line([left, top], [left, bottom]),
    ]
}

/// Cristiano's width-only splay in a 5000 × 3000 × 300 wall. Width and Height describe the fitted unit.
pub(crate) fn width_splay(category: &str) -> (Session, Id, Id) {
    width_splay_with(category, &[("-Wall Thickness / 2", 600, "Wall Thickness / 2", 500)])
}

/// Each cutter's endpoints through the wall, paired with its half width there.
pub(crate) fn width_splay_with(category: &str, cutters: &[(&str, i32, &str, i32)]) -> (Session, Id, Id) {
    let forms: Vec<_> = cutters
        .iter()
        .map(|&(from, a, to, b)| {
            json!({"host":{"plane":crate::family::CENTER_FRONT_BACK},"void":true,"cuts":"host",
               "from":from,"to":to,"sketch":rect(a,0,2100),"top":rect(b,0,2100)})
        })
        .collect();
    let mut s = Session::new();
    run(
        &mut s,
        "family",
        json!({"name":"Width Splay","category":category,"types":{"T":{}},
        "parameters":[{"name":"Width","value":1050},{"name":"Height","value":2100},{"name":"Sill Height","value":0}],
        "forms":forms}),
    );
    run(&mut s, "type", json!({"category":"wall","name":"Test 300","thickness":300}));
    let wall = run(&mut s, "wall", json!({"points":[[0,0],[5000,0]],"type":"Test 300","height":3000}))["ids"][0].as_u64().unwrap();
    let unit = run(&mut s, category, json!({"at":[2500,0],"family":"Width Splay"}))["id"].as_u64().unwrap();
    (s, wall, unit)
}

#[test]
fn a_void_only_family_keeps_its_ifc_opening_and_filling_without_an_empty_body() {
    use crate::step::V;
    for (category, class) in [("door", "IFCDOOR"), ("window", "IFCWINDOW")] {
        let (mut s, _, _) = width_splay(category);
        let text = ifc(&mut s);
        assert_eq!(super::opening_items(&text), ["IFCTRIANGULATEDFACESET"]);
        let file = crate::step::parse(text.as_bytes()).unwrap();
        let product = |class| file.entities.iter().find(|(_, e)| e.name == class).unwrap();
        let ((filling, element), (opening, _)) = (product(class), product("IFCOPENINGELEMENT"));
        let (_, link) = product("IFCRELFILLSELEMENT");
        assert_eq!(link.args[4..6], [V::Ref(*opening), V::Ref(*filling)]);
        assert_eq!(element.args[6], V::Null, "{class} has no solid of its own");
        for rep in file.entities.values().filter(|e| e.name == "IFCSHAPEREPRESENTATION") {
            assert!(matches!(&rep.args[3], V::List(items) if !items.is_empty()), "{rep:?}");
        }
    }
}

#[test]
fn width_splay_schedules_keep_the_nominal_area_instead_of_the_projected_outline() {
    for category in ["door", "window"] {
        let (s, _, unit) = width_splay(category);
        let sc = crate::model::Schedule {
            name: "Hosted unit area".into(),
            of: crate::schedule::MULTI.into(),
            categories: vec![category.into()],
            fields: vec![crate::schedule::Field { name: "Area".into(), ..Default::default() }],
            ..Default::default()
        };
        crate::schedule::check(&s.model, &sc).unwrap();
        let table = crate::schedule::table(&s.model, &sc).unwrap();
        assert_eq!(table.rows, [vec![json!(2.205)]], "{category} schedule");
        let voids = s.model.opening_voids_local(&s.model.elements[&unit]);
        let span = |axis: usize| {
            let coords = voids.iter().flatten().flatten().map(|p| p[axis]);
            coords.clone().fold(f64::NEG_INFINITY, f64::max) - coords.fold(f64::INFINITY, f64::min)
        };
        let projected = span(0) * span(2) / 1e6;
        assert!((projected - 2.52).abs() < 1e-6, "{category}: {projected}");
        assert!([2.205, 2.31, 2.10].into_iter().all(|area| (projected - area).abs() > 0.01));
    }
}

#[test]
fn opening_heights_follow_the_family_type_instance_host_thickness_and_placement() {
    let mut s = Session::new();
    run(
        &mut s,
        "family",
        json!({"name":"Band","category":"window","types":{"A":{"Type Rise":0},"B":{"Type Rise":500}},
        "parameters":[{"name":"Width","value":900},{"name":"Height","value":1800},{"name":"Sill Height","value":0},
                      {"name":"Type Rise","value":0},{"name":"Rise","instance":true,"value":0}],
        "forms":[{"void":true,"cuts":"host","profile":[[-450,-150],[450,-150],[450,150],[-450,150]],
                    "from":"Rise + Type Rise + Wall Thickness","to":"Rise + Type Rise + Wall Thickness + 100"},
                 {"void":true,"cuts":"host","profile":[[-450,-150],[450,-150],[450,150],[-450,150]],"from":1200,"to":1300}]}),
    );
    let (_, id) = wall_with(&mut s, 200.0, "Band");
    run(&mut s, "type", json!({"category":"wall","name":"Thicker","thickness":300}));
    let thick = run(&mut s, "wall", json!({"points":[[0,2000],[6000,2000]],"type":"Thicker"}))["ids"][0].as_u64().unwrap();
    let original = s.model.elements[&id].clone();
    let mut changed = original.clone();
    let visible = |e: &Element, z| s.model.opening_hole(e, z).is_some();
    assert!(visible(&original, 275.0) && visible(&original, 1250.0));
    assert!(!visible(&original, 300.0) && !visible(&original, 850.0), "upper ends and the gap between cutters");
    if let Element::Window(o) = &mut changed {
        o.params.insert("Rise".into(), json!(400));
    }
    assert!(!visible(&changed, 275.0) && visible(&changed, 675.0));
    if let Element::Window(o) = &mut changed {
        o.type_name = "B".into();
    }
    assert!(!visible(&changed, 675.0) && visible(&changed, 1175.0));
    if let Element::Window(o) = &mut changed {
        o.host = s.model.guid(thick);
    }
    assert!(!visible(&changed, 1175.0) && visible(&changed, 1275.0));
    if let Element::Window(o) = &mut changed {
        o.sill = 300.0;
    }
    assert!(!visible(&changed, 1275.0) && visible(&changed, 1575.0));
    assert!(visible(&original, 275.0));
    s.model_mut().families.get_mut("Band").unwrap().forms[0].to = crate::family::Expr::Number(250.0);
    assert!(s.model.opening_hole(&original, 225.0).is_some());
    assert!(s.model.opening_hole(&original, 275.0).is_none(), "the changed family replaces the previous height ranges");
}

impl Shape {
    fn install(self, s: &mut Session) {
        let exterior = "-Wall Thickness / 2";
        let interior = "Wall Thickness / 2";
        let (forms, height) = match self {
            Self::Splayed => (vec![json!({"sketch":rect(650,-200,1400), "top":rect(450,0,1200), "from":exterior, "to":interior})], 1200),
            Self::HalfSplayed => (
                vec![
                    json!({"sketch":rect(450,0,1200), "from":exterior, "to":0}),
                    json!({"sketch":rect(450,0,1200), "top":rect(650,0,1400), "from":0, "to":interior}),
                ],
                1200,
            ),
            Self::ArchToRect => {
                let arch = vec![
                    line([-450, 0], [450, 0]),
                    line([450, 0], [450, 900]),
                    json!({"start":[450,900],"end":[-450,900],"turn":180}),
                    line([-450, 900], [-450, 0]),
                ];
                (vec![json!({"sketch":arch,"top":rect(450,0,1350),"from":exterior,"to":interior})], 1350)
            }
        };
        let forms: Vec<_> = forms
            .into_iter()
            .map(|mut form| {
                form["host"] = json!({"plane":crate::family::CENTER_FRONT_BACK});
                form["void"] = json!(true);
                form["cuts"] = json!("host");
                form
            })
            .collect();
        run(
            s,
            "family",
            json!({"name":"Shaped Window", "category":"window", "types":{"A":{}}, "forms":forms,
            "parameters":[{"name":"Width","value":900},{"name":"Height","value":height},{"name":"Sill Height","value":900}]}),
        );
    }

    pub(crate) fn placed(self) -> (Session, Id, Id) {
        let mut s = Session::new();
        self.install(&mut s);
        let (wall, window) = wall_with(&mut s, 300.0, "Shaped Window");
        let Element::Window(o) = &s.model.elements[&window] else { panic!("expected the window") };
        let placed = s.model.opening_placement(o).unwrap();
        assert_eq!(placed.axes[1], [0.0, 1.0, 0.0]);
        assert_eq!(placed.origin, [3000.0, 0.0, 900.0]);
        (s, wall, window)
    }

    pub(crate) fn cut_volume(self, s: &Session, window: Id) -> f64 {
        let voids = s.model.opening_voids(&s.model.elements[&window]);
        let measured: f64 = voids.iter().map(|mesh| volume(mesh)).sum();
        let expected = match self {
            Self::Splayed => 466_000_000.0,
            Self::HalfSplayed => 377_500_000.0,
            Self::ArchToRect => {
                assert!(338_400_000.0 < measured && measured < 364_500_000.0, "arch volume {measured}");
                measured
            }
        };
        assert!((expected - measured).abs() < 1.0, "{self:?} fixture volume: {measured}, expected {expected}");
        expected
    }
}

const VIEW: View = View { angle: 0.0, scale: 0.5, cx: 3000.0, cy: 0.0, width: 1200, height: 1200 };

fn plan(s: &mut Session, cut: i32) -> Drawing {
    run(s, "modify", json!({"id":100000,"view_range":{"cut":cut}}));
    render::draw(&s.model, 100000, VIEW)
}

fn pixels(d: &Drawing) -> impl Fn(f64, f64) -> render::Rgb + use<> {
    let image = tiny_skia::Pixmap::decode_png(&render::png(d).unwrap()).unwrap();
    move |x, y| {
        let (u, v) = VIEW.px(P2(x, y));
        let p = image.pixel(u as u32, v as u32).unwrap();
        render::Rgb(p.red(), p.green(), p.blue())
    }
}

fn jambs(d: &Drawing, window: Id) -> Vec<(P2, P2)> {
    let mut edges = Vec::new();
    for (p, owner) in d.prims.iter().zip(&d.owners) {
        let Prim::Line { pts, closed, .. } = p else { continue };
        if *owner != Some(window) || pts.len() < 2 {
            continue;
        }
        edges.extend(pts.windows(2).map(|w| (VIEW.mm(w[0]), VIEW.mm(w[1]))));
        if *closed {
            edges.push((VIEW.mm(pts[pts.len() - 1]), VIEW.mm(pts[0])));
        }
    }
    edges.retain(|(a, b)| a.dist(*b) > 1e-6);
    edges
}

#[test]
fn the_plan_opens_only_the_part_of_the_splay_below_the_nominal_sill() {
    let (mut s, _, _) = Shape::Splayed.placed();
    let at = pixels(&plan(&mut s, 800));
    assert_ne!(at(3000.0, 100.0), POCHE, "the exterior reveal extends below the nominal sill");
    assert_eq!(at(3000.0, -100.0), POCHE, "the interior still has wall at this height");
}

#[test]
fn the_splayed_plan_shows_both_jambs_and_clears_the_face_strokes() {
    let (mut s, _, window) = Shape::Splayed.placed();
    let drawing = plan(&mut s, 1200);
    let at = pixels(&drawing);
    assert_ne!(at(2400.0, 130.0), POCHE);
    assert_eq!(at(2400.0, -130.0), POCHE);
    let edges = jambs(&drawing, window);
    // A straight jamb can be split where its section crosses a triangle edge.
    let mut matched = 0;
    for (outer, inner) in [(2350.0, 2550.0), (3650.0, 3450.0)] {
        let expected_x = |y: f64| outer + (inner - outer) * (150.0 - y) / 300.0;
        let mut spans: Vec<_> = edges
            .iter()
            .filter(|(a, b)| (a.0 - expected_x(a.1)).abs() < 2.0 && (b.0 - expected_x(b.1)).abs() < 2.0)
            .map(|(a, b)| (a.1.min(b.1), a.1.max(b.1)))
            .collect();
        matched += spans.len();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut end = -150.0;
        for (lo, hi) in spans {
            assert!((lo - end).abs() < 2.0, "jamb gap or overlap at {lo}, {end}");
            end = hi;
        }
        assert!((end - 150.0).abs() < 2.0, "missing jamb at {outer}: {edges:?}");
    }
    assert_eq!(matched, edges.len(), "all opening strokes belong to the two sloping jambs: {edges:?}");
    for sign in [-1.0, 1.0] {
        assert_eq!(at(3000.0, sign * 151.0), render::PAPER, "the open face stroke");
        let cleared = drawing.prims.iter().zip(&drawing.owners).any(|(p, owner)| {
            *owner == Some(window)
                && matches!(p,
            Prim::Fill{rings,color} if *color==render::PAPER && rings.iter().any(|r| crate::geom::contains(
                &r.iter().map(|p| VIEW.mm(*p)).collect::<Vec<_>>(),P2(3000.0,sign*153.0))))
        });
        assert!(cleared, "the opening itself clears the full stroke on side {sign}");
    }
}

#[test]
fn adjoining_half_depth_voids_have_no_jamb_across_the_middle_of_the_wall() {
    let (mut s, _, window) = Shape::HalfSplayed.placed();
    let drawing = plan(&mut s, 1200);
    let at = pixels(&drawing);
    assert_eq!(at(2500.0, 75.0), POCHE);
    assert_ne!(at(2500.0, -110.0), POCHE);
    assert!(!jambs(&drawing, window).iter().any(|(a, b)| a.1.abs() < 1.0 && b.1.abs() < 1.0), "the two half voids meet across open space");
}

#[test]
fn a_window_is_picked_through_the_overlap_of_its_two_host_cutters() {
    let (mut s, _, window) = Shape::HalfSplayed.placed();
    // Carry the straight cutter 75 mm into the splayed half of the opening.
    s.model_mut().families.get_mut("Shaped Window").unwrap().forms[0].to = crate::family::Expr::Number(75.0);
    let drawing = plan(&mut s, 1200);
    let cutters = s.model.opening_voids(&s.model.elements[&window]);
    for (y, n) in [(75.0, 1), (-50.0, 2), (-110.0, 1)] {
        let p = P2(3000.0, y);
        let covers =
            cutters.iter().filter(|cut| crate::view3d::level_slice(cut, 1200.0).iter().any(|r| crate::geom::contains(r, p))).count();
        assert_eq!(covers, n, "fixture at {y}");
        assert_eq!(drawing.pick(VIEW.px(p), 0.0), Some(window), "click inside {n} cutters at {y}");
    }
}

#[test]
fn an_arched_exterior_blended_to_a_rectangular_interior_has_a_slanting_jamb() {
    let (mut s, _, window) = Shape::ArchToRect.placed();
    let drawing = plan(&mut s, 2100);
    let at = pixels(&drawing);
    // Both probes clear the wall face pen, which extends 17.5 mm into the wall at this view scale.
    assert_eq!(at(2600.0, 120.0), POCHE, "solid beside the arch");
    assert_eq!(at(2650.0, -120.0), render::PAPER, "open at the rectangular end");
    assert!(jambs(&drawing, window).iter().any(|(a, b)| (a.0 - b.0).abs() > 5.0 && (a.1 - b.1).abs() > 1.0));
    run(&mut s, "delete", json!({"ids": [window]}));
    let uncut = pixels(&plan(&mut s, 2100));
    assert_eq!(uncut(2600.0, 120.0), POCHE);
    assert_eq!(uncut(2650.0, -120.0), POCHE);
    // Even outside the permitted 6 mm paper mask the wall's wide printed outline must break at the opening.
    for y in [-161.0, 161.0] {
        assert_ne!(uncut(3000.0, y), render::PAPER, "the uncut wall's face pen reaches this point");
        assert_eq!(at(3000.0, y), render::PAPER, "the cut interrupts the host's full pen");
    }
}

#[test]
fn shaped_reveals_follow_the_void_profile_in_sections_along_the_wall() {
    for shape in SHAPES {
        let (mut s, wall, _) = shape.placed();
        let probes: &[(f64, f64, f64, bool)] = match shape {
            Shape::Splayed => &[
                (75.0, 2450.0, 1500.0, false),
                (75.0, 2350.0, 1500.0, true),
                (75.0, 3000.0, 2200.0, false),
                (-75.0, 2450.0, 1500.0, true),
                (-75.0, 2550.0, 1500.0, false),
                (-75.0, 3000.0, 2200.0, true),
            ],
            Shape::HalfSplayed => &[
                (75.0, 2500.0, 1500.0, true),
                (75.0, 3000.0, 2150.0, true),
                (-75.0, 2500.0, 1500.0, false),
                (-75.0, 3000.0, 2150.0, false),
            ],
            Shape::ArchToRect => &[(140.0, 2650.0, 2150.0, true), (140.0, 3000.0, 2200.0, false), (-140.0, 2650.0, 2150.0, false)],
        };
        for &(y, x, z, filled) in probes {
            assert_eq!(wall_filled_at(&mut s, wall, y)(x, z), filled, "{shape:?} at {x}, {y}, {z}");
        }
    }
}

/// Count crossings of a ray along y, away from triangle and opening boundaries.
fn crossings(tris: &[[P3; 3]], x: f64) -> usize {
    let ray = P2(x + 0.37, 1500.13);
    tris.iter()
        .filter(|tri| {
            let [a, b, c] = tri.map(|p| P2(p[0], p[2]));
            let det = (b - a).cross(c - a);
            if det.abs() < 1e-9 {
                return false;
            }
            let (u, v) = ((ray - a).cross(c - a) / det, (b - a).cross(ray - a) / det);
            u >= 0.0 && v >= 0.0 && u + v <= 1.0
        })
        .count()
}

fn check_cut_wall(s: &Session, wall: Id, expected: f64) {
    let solids = crate::view3d::solids(&s.model);
    let mut triangles = Vec::new();
    for solid in solids.iter().filter(|solid| solid.owner() == wall) {
        let Solid::Mesh { cut: true, tris, .. } = solid else { panic!("expected the cut wall mesh") };
        triangles.extend_from_slice(tris);
    }
    let actual = volume(&triangles);
    assert!((actual - expected).abs() < 100_000.0, "net solid volume {actual}, expected {expected}");
    assert_eq!(crossings(&triangles, 3000.0), 0, "clear through the opening");
    assert!(crossings(&triangles, 1000.0) >= 2, "both faces of the solid wall");
}

#[test]
fn the_three_shaped_voids_cut_their_volume_from_the_wall_mesh_without_an_internal_membrane() {
    for shape in SHAPES {
        let (s, wall, window) = shape.placed();
        check_cut_wall(&s, wall, 5.4e9 - shape.cut_volume(&s, window));
    }
}

#[test]
fn flush_door_and_window_voids_leave_the_wall_open_through_both_faces() {
    for (category, height, sill) in [("door", 2100, 0), ("window", 1200, 900)] {
        let mut s = Session::new();
        run(
            &mut s,
            "family",
            json!({"name":"Flush","category":category,"types":{"A":{}},"forms":[{
            "host":{"plane":crate::family::CENTER_FRONT_BACK}, "sketch":rect(450,0,height),"void":true,"cuts":"host",
            "from":"-Wall Thickness / 2","to":"Wall Thickness / 2"
        }],"parameters":[{"name":"Width","value":900},{"name":"Height","value":height},{"name":"Sill Height","value":sill}]}),
        );
        run(&mut s, "type", json!({"category":"wall","name":"Flush Host","thickness":300}));
        let wall = run(&mut s, "wall", json!({"points":[[0,0],[6000,0]],"type":"Flush Host","height":3000}))["ids"][0].as_u64().unwrap();
        run(&mut s, category, json!({"family":"Flush","at":[3000,0]}));
        check_cut_wall(&s, wall, 5.4e9 - 900.0 * f64::from(height) * 300.0);
    }
}

#[test]
fn exported_ifc_openings_have_the_vertices_and_triangles_of_each_shaped_void() {
    use crate::step::{Entity, File, V};

    fn list(value: &V) -> &[V] {
        let V::List(values) = value else { panic!("expected a STEP list, got {value:?}") };
        values
    }
    fn entity<'a>(file: &'a File, value: &V, kind: &str) -> &'a Entity {
        let V::Ref(id) = value else { panic!("expected STEP reference, got {value:?}") };
        let ent = &file.entities[id];
        assert_eq!(ent.name, kind);
        ent
    }
    fn point(value: &V) -> P3 {
        let xyz: &[V; 3] = list(value).try_into().unwrap();
        std::array::from_fn(|i| match &xyz[i] {
            V::Real(n) => *n,
            V::Int(n) => *n as f64,
            other => panic!("bad coordinate {other:?}"),
        })
    }
    fn key(point: P3) -> [i64; 3] {
        point.map(|v| (v * 1000.0).round() as i64)
    }
    fn triangles(mesh: &[[P3; 3]]) -> Vec<[[i64; 3]; 3]> {
        let mut result: Vec<_> = mesh
            .iter()
            .filter_map(|t| {
                let mut t = t.map(key);
                t.sort();
                (t[0] != t[1] && t[1] != t[2]).then_some(t)
            })
            .collect();
        result.sort();
        result
    }

    for shape in SHAPES {
        let (mut s, _, window) = shape.placed();
        let expected = s.model.opening_voids_local(&s.model.elements[&window]);
        let file = crate::step::parse(ifc(&mut s).as_bytes()).unwrap();
        let opening = file.entities.values().find(|e| e.name == "IFCOPENINGELEMENT").unwrap();
        let definition = entity(&file, &opening.args[6], "IFCPRODUCTDEFINITIONSHAPE");
        let [representation] = list(&definition.args[2]) else { panic!("expected one opening representation") };
        let body = entity(&file, representation, "IFCSHAPEREPRESENTATION");
        let items = list(&body.args[3]);
        assert_eq!(items.len(), if matches!(shape, Shape::HalfSplayed) { 2 } else { 1 });
        assert_eq!(items.len(), expected.len());
        for (item, mesh) in items.iter().zip(expected) {
            let item = entity(&file, item, "IFCTRIANGULATEDFACESET");
            let coords = entity(&file, &item.args[0], "IFCCARTESIANPOINTLIST3D");
            let points: Vec<_> = list(&coords.args[0]).iter().map(point).collect();
            let unique = |pts: Vec<P3>| pts.into_iter().map(key).collect::<std::collections::BTreeSet<_>>();
            assert_eq!(unique(points.clone()), unique(mesh.iter().flatten().copied().collect()), "{shape:?} vertices");
            if matches!(shape, Shape::Splayed) {
                let mut corners = Vec::new();
                for (half_width, y, bottom, top) in [(650.0, 150.0, -200.0, 1400.0), (450.0, -150.0, 0.0, 1200.0)] {
                    for x in [-half_width, half_width] {
                        for z in [bottom, top] {
                            corners.push([x, y, z]);
                        }
                    }
                }
                assert_eq!(unique(points.clone()), unique(corners), "eight corners at the two specified wall faces");
            }
            let faces: Vec<[P3; 3]> = list(&item.args[3])
                .iter()
                .map(|face| {
                    let indices: &[V; 3] = list(face).try_into().unwrap();
                    std::array::from_fn(|i| {
                        let V::Int(index) = indices[i] else { panic!("expected one-based vertex index") };
                        points[usize::try_from(index - 1).unwrap()]
                    })
                })
                .collect();
            assert_eq!(triangles(&faces), triangles(&mesh), "{shape:?} triangles");
        }
    }
}
