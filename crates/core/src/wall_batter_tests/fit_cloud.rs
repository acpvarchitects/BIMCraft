use std::io::Write;
use std::path::Path;

use serde_json::{Value, json};

use super::{fails, near, run, session, wall, wall_of};
use crate::engine::Session;
use crate::geom::P2;
use crate::step::V;
use crate::walls::shape::{self, Face};

const FIT: &str = "fit_wall_face_to_cloud";

fn scan_file(path: &Path, points: impl IntoIterator<Item = [f64; 3]>) {
    let mut file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    for [x, y, z] in points {
        writeln!(file, "{x:.6} {y:.6} {z:.6}").unwrap();
    }
}

fn face_scan(s: &Session, wall: u64, face: Face, offset: impl Fn(f64, f64) -> f64) -> Vec<[f64; 3]> {
    let w = wall_of(s, wall);
    (0..=8)
        .flat_map(|u| (0..=6).map(move |v| (f64::from(u) * 500.0, f64::from(v) * 500.0)))
        .map(|(u, v)| shape::face_point_with_offset(&s.model, w, face, P2(u, v), offset(u, v)))
        .collect()
}

fn placed_scan(s: &mut Session, path: &Path, points: impl IntoIterator<Item = [f64; 3]>) -> u64 {
    scan_file(path, points);
    run(s, "point_cloud", json!({"path": path, "units": "mm", "origin": "file"}))["id"].as_u64().unwrap()
}

fn bulge(u: f64, v: f64) -> f64 {
    1.0 - ((u - 2000.0).abs() / 2000.0).max((v - 1500.0).abs() / 1500.0)
}

fn fit(s: &mut Session, id: u64, face: Face, cloud: u64, preview: bool) -> Value {
    run(s, FIT, json!({"id": id, "face": face, "cloud": cloud, "preview": preview}))
}

fn offset(s: &Session, id: u64, face: Face) -> f64 {
    shape::face_offset_at(&s.model, wall_of(s, id), face, P2(2000.0, 1500.0))
}

#[test]
fn a_two_sided_scan_fits_the_selected_nominal_face_and_exports_the_wall_body() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let exterior = face_scan(&s, id, Face::Exterior, |u, v| 90.0 * bulge(u, v));
    let interior = face_scan(&s, id, Face::Interior, |u, v| -45.0 * bulge(u, v));
    let cloud = placed_scan(&mut s, &dir.path().join("two-sides.xyz"), exterior.into_iter().chain(interior));
    let before = s.model.clone();
    let steps = s.undo_len();
    let preview =
        s.reading("test preview", |s| s.execute(FIT, &json!({"id": id, "face": "exterior", "cloud": cloud, "preview": true}))).unwrap();
    assert_eq!(*s.model, *before);
    assert_eq!(s.undo_len(), steps);
    assert_eq!(preview["preview"], true);
    assert_eq!(preview["changed"], true);
    assert_eq!(preview["matched_points"], 63);
    assert!(preview["coverage"].as_f64().unwrap() >= 0.95, "{preview}");
    assert!(preview["rms_mm"].as_f64().unwrap() < 15.0, "{preview}");
    assert!(preview["max_mm"].as_f64().unwrap() < 30.0, "{preview}");

    let mut applied = fit(&mut s, id, Face::Exterior, cloud, false);
    assert_eq!(applied["preview"], false);
    applied["preview"] = json!(true);
    assert_eq!(applied, preview);
    assert_eq!(s.undo_len(), steps + 1);
    assert!(near(offset(&s, id, Face::Exterior), 90.0, 20.0));
    assert!(wall_of(&s, id).shape.interior.is_none());
    let fitted_exterior = wall_of(&s, id).shape.exterior.clone();

    let other = fit(&mut s, id, Face::Interior, cloud, false);
    assert_eq!(other["matched_points"], 63);
    assert!(near(offset(&s, id, Face::Interior), -45.0, 10.0));
    assert_eq!(wall_of(&s, id).shape.exterior, fitted_exterior);
    assert!(super::meshes(&s, id, false).iter().all(|tris| !tris.is_empty() && super::closed(tris)));

    let bimc = dir.path().join("fit.bimc");
    run(&mut s, "save", json!({"path": bimc}));
    let mut restored = Session::new();
    run(&mut restored, "open", json!({"path": bimc}));
    assert_eq!(restored.model.elements.get(id), s.model.elements.get(id));
    assert_eq!(restored.model.elements.get(cloud), s.model.elements.get(cloud));
    assert_eq!(restored.model.guid(id), s.model.guid(id));

    let ifc = dir.path().join("fit.ifc");
    run(&mut restored, "save", json!({"path": ifc}));
    let step = crate::step::parse(&std::fs::read(ifc).unwrap()).unwrap();
    let entity = |arg: &V| match arg {
        V::Ref(id) => &step.entities[id],
        _ => panic!("expected an IFC entity reference"),
    };
    let wall = step.entities.values().find(|e| e.name == "IFCWALL").unwrap();
    let V::List(representations) = &entity(&wall.args[6]).args[2] else { panic!("expected wall representations") };
    let body = representations.iter().map(entity).find(|e| matches!(&e.args[1], V::Str(s) if s == "Body")).unwrap();
    let V::List(items) = &body.args[3] else { panic!("expected body representation items") };
    assert!(!items.is_empty() && items.iter().all(|v| entity(v).name == "IFCTRIANGULATEDFACESET"));
}

#[test]
fn refitting_with_a_second_scan_keeps_control_identities_smoothing_and_creases() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let first = face_scan(&s, id, Face::Exterior, |u, v| 50.0 * bulge(u, v));
    let second = face_scan(&s, id, Face::Exterior, |u, v| 120.0 * bulge(u, v));
    let first = placed_scan(&mut s, &dir.path().join("first.xyz"), first);
    let second = placed_scan(&mut s, &dir.path().join("replacement.xyz"), second);
    let face = Face::Exterior;
    fit(&mut s, id, face, first, false);
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": face, "at": [170, 235], "z": 7.0}));
    run(&mut s, "add_wall_face_split_line", json!({"id": id, "face": face, "a": [0, 0], "b": [170, 235]}));
    run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": face, "smooth": true}));
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": "interior", "at": [210, 405], "z": -5.0}));
    let before = wall_of(&s, id).shape.clone();
    let old_offset = offset(&s, id, face);
    let steps = s.undo_len();
    fit(&mut s, id, face, second, false);
    assert_eq!(s.undo_len(), steps + 1);
    let after = wall_of(&s, id).shape.clone();
    assert!(offset(&s, id, face) > old_offset + 50.0, "{old_offset}");
    assert_eq!(after.interior, before.interior);
    let old_face = before.exterior.as_ref().unwrap();
    let new_face = after.exterior.as_ref().unwrap();
    assert!(new_face.is_smooth());
    let (old, new) = (old_face.points().unwrap(), new_face.points().unwrap());
    assert_eq!(new.lines, old.lines);
    assert_eq!(new.points.len(), old.points.len());
    for (old, new) in old.points.iter().zip(&new.points) {
        assert_eq!((new.id, new.guid, new.at), (old.id, old.guid, old.at));
        if old.at == P2(170.0, 235.0) {
            assert_eq!(new.z, old.z);
        }
    }
    let same = fit(&mut s, id, face, second, false);
    assert_eq!(same["changed"], false, "{same}");
    assert_eq!(s.undo_len(), steps + 1);
    run(&mut s, "undo", json!({}));
    assert_eq!(wall_of(&s, id).shape, before);
    run(&mut s, "redo", json!({}));
    assert_eq!(wall_of(&s, id).shape, after);
}

#[test]
fn a_fit_uses_the_clouds_instance_transform_and_wall_local_coordinates() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = run(
        &mut s,
        "wall",
        json!({"points": [[8765, -2321], [11165, 879]], "type": "Thick", "location": "centre",
               "level": "Level 2", "base_offset": 350, "height": 3000}),
    )["ids"][0]
        .as_u64()
        .unwrap();
    let world = face_scan(&s, id, Face::Exterior, |_, _| 65.0);
    let placed_at = P2(7000.0, -1800.0);
    let level_z = s.model.own_base(wall_of(&s, id)) - 350.0;
    let raised = 180.0;
    let angle: f64 = 27.0;
    let (sin, cos) = angle.to_radians().sin_cos();
    // Generate the file coordinates by applying the inverse of the intended placement by hand.
    let raw = world
        .iter()
        .map(|&[x, y, z]| {
            let d = P2(x, y) - placed_at;
            [d.0 * cos + d.1 * sin, d.1 * cos - d.0 * sin, z - level_z - raised]
        })
        .collect::<Vec<_>>();
    // As the importer recentres its stored points, restore that centre by placing the instance at the world image of it.
    let origin: [f64; 3] = std::array::from_fn(|i| {
        (raw.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min) + raw.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max)) * 0.5
    });
    let at = placed_at + P2(origin[0] * cos - origin[1] * sin, origin[0] * sin + origin[1] * cos);
    let path = dir.path().join("placed.xyz");
    scan_file(&path, raw);
    let cloud = run(
        &mut s,
        "point_cloud",
        json!({"path": path, "units": "mm", "at": at, "angle": angle,
        "level": "Level 2", "offset": raised + origin[2]}),
    )["id"]
        .as_u64()
        .unwrap();
    let guid = s.model.guid(cloud);
    let reply = run(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": guid, "spacing": 500, "reach": 150}));
    assert!(reply["matched_points"].as_u64().unwrap() >= 50, "{reply}");
    assert!(near(offset(&s, id, Face::Exterior), 65.0, 2.0));
}

#[test]
fn a_fit_rejects_perpendicular_scan_clutter_and_keeps_the_face_at_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(&mut s, "type", json!({"category": "window", "name": "Opening", "width": 1000, "height": 1500}));
    run(&mut s, "window", json!({"wall": id, "type": "Opening", "offset": 2000, "sill": 750}));

    // Both sides of the actual wall, on a 50 mm measurement grid, with a 60 mm
    // exterior displacement rising to a local 120 mm bulge.
    let mut samples = Vec::new();
    for u in (0_i32..=4000).step_by(50) {
        for v in (0_i32..=3000).step_by(50) {
            if u > 1500 && u < 2500 && v > 750 && v < 2250 {
                continue;
            }
            let radius = f64::from((u - 1000).abs().max((v - 1500).abs()));
            let bulge = 60.0 * ((450.0 - radius) / 200.0).clamp(0.0, 1.0);
            samples.push([f64::from(u), 210.0 + bulge, f64::from(v)]);
            samples.push([f64::from(u), -180.0, f64::from(v)]);
        }
    }
    let clean = placed_scan(&mut s, &dir.path().join("clean.xyz"), samples.iter().copied());
    let reference = fit(&mut s, id, Face::Exterior, clean, true);

    // The floor and soffit lie against the face. The nearby wall returns at
    // u=3900, and a scan catches both vertical reveals behind the window jambs.
    for u in (0..=4000).step_by(25) {
        for y in (220..=390).step_by(5) {
            samples.push([f64::from(u), f64::from(y), 0.0]);
            samples.push([f64::from(u), f64::from(y), 3000.0]);
        }
    }
    for v in (25..3000).step_by(25) {
        for y in (220..=390).step_by(5) {
            samples.push([3900.0, f64::from(y), f64::from(v)]);
        }
    }
    for u in [1500.0, 2500.0] {
        for v in (775..2250).step_by(25) {
            for y in (-175..=205).step_by(5) {
                samples.push([u, f64::from(y), f64::from(v)]);
            }
        }
    }
    let clutter = placed_scan(&mut s, &dir.path().join("clutter.xyz"), samples);
    let fitted = fit(&mut s, id, Face::Exterior, clutter, false);
    let wall = wall_of(&s, id);
    let offsets = shape::face_offsets(&s.model, wall, Face::Exterior);
    for (at, expected) in [
        (P2(2000.0, 0.0), 60.0),
        (P2(2000.0, 3000.0), 60.0),
        (P2(4000.0, 1000.0), 60.0),
        (P2(0.0, 1000.0), 60.0),
        (P2(2500.0, 1500.0), 60.0),
        (P2(2650.0, 1500.0), 60.0),
        (P2(1000.0, 1500.0), 120.0),
    ] {
        let actual = offsets(at);
        assert!(near(actual, expected, 1.0), "at {at:?}, got {actual} mm, expected {expected} mm");
    }
    let reference_points = reference["matched_points"].as_f64().unwrap();
    assert!(near(fitted["matched_points"].as_f64().unwrap(), reference_points, reference_points * 0.1), "{fitted}");
    for metric in ["rms_mm", "max_mm"] {
        let limit = reference[metric].as_f64().unwrap() + 1.0;
        assert!(fitted[metric].as_f64().unwrap() < limit, "{metric} in {fitted} should be below {limit} mm");
    }
}

fn flat_wall_scan(visible: impl Fn(f64, f64) -> bool) -> Vec<[f64; 3]> {
    let mut points = Vec::new();
    for u in (0..=4000).step_by(50).map(f64::from) {
        for v in (0..=3000).step_by(50).map(f64::from) {
            if visible(u, v) {
                points.push([u, 210.0, v]);
            }
        }
    }
    points
}

fn check_flat_fit_with_clutter(s: &mut Session, id: u64, clean: Vec<[f64; 3]>, clutter: Vec<[f64; 3]>, sites: &[P2], case: &str) {
    let dir = tempfile::tempdir().unwrap();
    let reference = placed_scan(s, &dir.path().join("reference.xyz"), clean.iter().copied());
    let contaminated = placed_scan(s, &dir.path().join("clutter.xyz"), clean.into_iter().chain(clutter));
    for spacing in [500, 1000, 2000] {
        let parameters = |cloud| json!({"id": id, "face": "exterior", "cloud": cloud, "spacing": spacing});
        let expected = run(s, FIT, parameters(reference));
        let offsets = shape::face_offsets(&s.model, wall_of(s, id), Face::Exterior);
        assert!(sites.iter().all(|&at| near(offsets(at), 60.0, 0.01)), "{case} at grid spacing {spacing} mm");
        run(s, "undo", json!({}));

        let actual = run(s, FIT, parameters(contaminated));
        let w = wall_of(s, id);
        let controls = &w.shape.exterior.as_ref().unwrap().points().unwrap().points;
        for control in controls {
            assert!(
                near(control.z, 60.0, 1.0),
                "{case} control at {:?} with a {spacing} mm grid: {} mm, expected 60 mm",
                control.at,
                control.z
            );
        }
        let offsets = shape::face_offsets(&s.model, w, Face::Exterior);
        for &at in sites {
            let measured = offsets(at);
            assert!(near(measured, 60.0, 1.0), "{case} at {at:?} with a {spacing} mm grid: {measured} mm, expected 60 mm");
        }
        let max = actual["max_mm"].as_f64().unwrap();
        let clean_max = expected["max_mm"].as_f64().unwrap();
        assert!(max <= clean_max + 10.0, "{case} at grid spacing {spacing} mm: {max} mm max, clean fit {clean_max} mm");
        run(s, "undo", json!({}));
    }
}

#[test]
fn a_fit_rejects_splayed_window_reveals_at_each_control_spacing() {
    for degrees in [45.0_f64, 60.0] {
        let mut s = session();
        let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
        run(&mut s, "type", json!({"category": "window", "name": "Opening", "width": 1000, "height": 1500}));
        run(&mut s, "window", json!({"wall": id, "type": "Opening", "offset": 2000, "sill": 750}));
        let slope = degrees.to_radians().tan();
        let widen = 180.0 / slope;
        // The modeled opening is rectangular. The surveyed opening widens toward the exterior along both jambs.
        let clean = flat_wall_scan(|u, v| !(u > 1500.0 - widen && u < 2500.0 + widen && v > 750.0 && v < 2250.0));
        let mut reveals = Vec::new();
        for d in (-115..60).step_by(5).map(f64::from) {
            let spread = (d + 120.0) / slope;
            for v in (775..2250).step_by(25).map(f64::from) {
                reveals.extend([[1500.0 - spread, 150.0 + d, v], [2500.0 + spread, 150.0 + d, v]]);
            }
        }
        let sites = [P2(1000.0, 1500.0), P2(1500.0, 1500.0), P2(2500.0, 1500.0), P2(3000.0, 1500.0)];
        check_flat_fit_with_clutter(&mut s, id, clean, reveals, &sites, &format!("{degrees}° splayed reveal"));
    }
}

#[test]
fn a_fit_rejects_an_oblique_junction_where_it_occludes_the_wall_end_at_each_control_spacing() {
    for degrees in [45.0_f64, 60.0] {
        let mut s = session();
        let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
        let slope = degrees.to_radians().tan();
        // The portion of the wall behind the junction has no measurements.
        let clean = flat_wall_scan(|u, _| u < 3900.0);
        let mut junction = Vec::new();
        for d in (65..=250).step_by(5).map(f64::from) {
            let u = 3900.0 + (d - 60.0) / slope;
            if u <= 4000.0 {
                junction.extend((0..=3000).step_by(25).map(|v| [u, 150.0 + d, f64::from(v)]));
            }
        }
        let sites = [P2(3500.0, 1500.0), P2(3850.0, 1500.0), P2(4000.0, 1500.0)];
        check_flat_fit_with_clutter(&mut s, id, clean, junction, &sites, &format!("{degrees}° occluded junction"));
    }
}

fn scan_uniform() -> impl FnMut() -> f64 {
    scan_uniform_from(0x1234567)
}

fn scan_uniform_from(mut seed: u64) -> impl FnMut() -> f64 {
    move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1_u64 << 53) as f64
    }
}

fn scan_noise(uniform: &mut impl FnMut() -> f64) -> f64 {
    let (a, b) = (uniform(), uniform());
    3.0 * (-2.0 * a.max(1e-12).ln()).sqrt() * (std::f64::consts::TAU * b).cos()
}

fn noisy_wall_scan(height: i32, pitch: usize, uniform: &mut impl FnMut() -> f64, visible: impl Fn(f64, f64) -> bool) -> Vec<[f64; 3]> {
    let mut samples = Vec::new();
    for u in (0..=4000).step_by(pitch).map(f64::from) {
        for v in (0..=height).step_by(pitch).map(f64::from) {
            if visible(u, v) {
                let (u, v) = (u + 0.5 * uniform(), v + 0.5 * uniform());
                samples.push([u, 210.0 + scan_noise(uniform), v]);
            }
        }
    }
    samples
}

fn add_oblique_scan(
    samples: &mut Vec<[f64; 3]>,
    uniform: &mut impl FnMut() -> f64,
    station: f64,
    slope: f64,
    depths: std::ops::RangeInclusive<i32>,
    heights: std::ops::RangeInclusive<i32>,
) {
    for d in depths.step_by(2).map(f64::from) {
        let u = station + (d - 60.0) / slope;
        samples.extend(heights.clone().step_by(5).map(|v| [u, 150.0 + d + scan_noise(uniform), f64::from(v)]));
    }
}

fn dense_junction_scan(
    junction: f64,
    far_side: Option<f64>,
    slope: f64,
    height: i32,
    wall_pitch: usize,
    reach: i32,
) -> (Vec<[f64; 3]>, usize) {
    let mut uniform = scan_uniform();
    // A fin leaves the wall visible again beyond its far side.
    let mut samples = noisy_wall_scan(height, wall_pitch, &mut uniform, |u, _| u < junction || far_side.is_some_and(|far| u >= far));
    let wall_count = samples.len();
    // A dense oblique junction runs from the true face to the search reach. Its far
    // edge leaves a narrow strip at nearly constant depth after projection clips it.
    for station in std::iter::once(junction).chain(far_side) {
        add_oblique_scan(&mut samples, &mut uniform, station, slope, 62..=reach, 0..=height);
    }
    (samples, wall_count)
}

#[test]
fn a_fit_rejects_the_reach_clipped_edge_of_dense_oblique_masonry() {
    let dir = tempfile::tempdir().unwrap();
    for (junction, spacings) in [(2000, &[500, 1000, 2000][..]), (2025, &[500][..]), (3750, &[500][..])] {
        let mut s = session();
        let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
        let (samples, wall_count) = dense_junction_scan(f64::from(junction), None, 1.0, 3000, 5, 250);
        // At station 3750 the nearest control beyond the occlusion is at the wall end.
        // A clean fit measures the residual of interpolating to the unsampled end corners.
        let clean =
            (junction == 3750).then(|| placed_scan(&mut s, &dir.path().join("clean-end.xyz"), samples[..wall_count].iter().copied()));
        let cloud = placed_scan(&mut s, &dir.path().join(format!("dense-junction-{junction}.xyz")), samples);
        for &spacing in spacings {
            let parameters = |cloud| json!({"id": id, "face": "exterior", "cloud": cloud, "spacing": spacing, "reach": 250});
            let max_limit = clean.map_or(16.0, |clean| {
                let reference = run(&mut s, FIT, parameters(clean));
                run(&mut s, "undo", json!({}));
                reference["max_mm"].as_f64().unwrap() + 4.0
            });
            let fitted = run(&mut s, FIT, parameters(cloud));
            let w = wall_of(&s, id);
            let case = format!("junction at {junction} mm with {spacing} mm spacing");
            let controls = &w.shape.exterior.as_ref().unwrap().points().unwrap().points;
            for control in controls {
                // The cell beyond the junction can contain a few genuine intersection
                // returns. They can support a control only near the true wall depth.
                let tolerance = if control.at.0 <= f64::from(junction) { 2.0 } else { 12.0 };
                assert!(near(control.z, 60.0, tolerance), "{case}, at {:?}: {} mm, expected 60 mm", control.at, control.z);
            }
            let offsets = shape::face_offsets(&s.model, w, Face::Exterior);
            let near_junction = f64::from(junction / spacing * spacing - 50);
            for at in [P2(1000.0, 1500.0), P2(near_junction, 750.0), P2(near_junction, 2250.0)] {
                let measured = offsets(at);
                assert!(near(measured, 60.0, 2.0), "{case}, at {at:?}: {measured} mm, expected 60 mm");
            }
            let matched = fitted["matched_points"].as_u64().unwrap() as usize;
            assert!((wall_count * 99 / 100..=wall_count * 102 / 100).contains(&matched), "{case}: {fitted}");
            assert!(fitted["max_mm"].as_f64().unwrap() < max_limit, "{case}, maximum should be below {max_limit} mm: {fitted}");
            run(&mut s, "undo", json!({}));
        }
    }
}

fn short_wall(s: &mut Session) -> u64 {
    run(s, "wall", json!({"points": [[0, 0], [4000, 0]], "type": "Thick", "height": 1000, "location": "centre"}))["ids"][0]
        .as_u64()
        .unwrap()
}

fn fit_dense_junction_on_short_wall(samples: Vec<[f64; 3]>, reach: i32) -> (Session, u64, Value) {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = short_wall(&mut s);
    let cloud = placed_scan(&mut s, &dir.path().join("junction.xyz"), samples);
    let fitted = run(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": cloud, "spacing": 500, "reach": reach}));
    (s, id, fitted)
}

fn check_projecting_profile(case: &str, wall_offset: f64, rise_at: impl Fn(f64) -> f64, keep_relief: bool) {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = short_wall(&mut s);
    let mut samples = Vec::new();
    let mut clean = Vec::new();
    for u in (0_i32..=4000).step_by(5) {
        let rise = rise_at(f64::from(u));
        for v in (0_i32..=1000).step_by(10) {
            let noise = if keep_relief { 0.0 } else { 0.6 * f64::from((17 * u + 37 * v).rem_euclid(11) - 5) };
            let point = [f64::from(u), 150.0 + wall_offset + rise + noise, f64::from(v)];
            samples.push(point);
            if !keep_relief && rise == 0.0 {
                clean.push(point);
            }
        }
    }
    let sample_count = samples.len() as u64;
    let cloud = placed_scan(&mut s, &dir.path().join("profile.xyz"), samples);
    let params = |cloud| json!({"id": id, "face": "exterior", "cloud": cloud, "spacing": 250, "reach": 250});
    let reference = (!keep_relief).then(|| {
        let clean_cloud = placed_scan(&mut s, &dir.path().join("clean.xyz"), clean);
        let reference = run(&mut s, FIT, params(clean_cloud));
        run(&mut s, "undo", json!({}));
        reference
    });
    let actual = run(&mut s, FIT, params(cloud));
    let matched = actual["matched_points"].as_u64().unwrap();
    let w = wall_of(&s, id);
    if let Some(reference) = reference {
        let controls = &w.shape.exterior.as_ref().unwrap().points().unwrap().points;
        for control in controls {
            assert!(near(control.z, wall_offset, 6.0), "{case} at {:?}: projected control is {} mm", control.at, control.z);
        }
        let clean_count = reference["matched_points"].as_u64().unwrap();
        assert!((clean_count * 99 / 100..=clean_count * 103 / 100).contains(&matched), "{case}: {matched} returns, clean {clean_count}");
        let clean_max = reference["max_mm"].as_f64().unwrap();
        assert!(actual["max_mm"].as_f64().unwrap() < clean_max + 10.0, "{case}: {actual}, clean {reference}");
    } else {
        let offsets = shape::face_offsets(&s.model, w, Face::Exterior);
        let main = offsets(P2(1000.0, 500.0));
        assert!(near(main, wall_offset, 2.0), "{case}: surrounding wall is {main} mm, expected {wall_offset} mm");
        let crest = offsets(P2(2000.0, 500.0));
        assert!(near(crest, wall_offset + rise_at(2000.0), 5.0), "{case}: fitted crest is {crest} mm");
        assert!(matched >= sample_count * 97 / 100, "{case}: only {matched} of {sample_count} returns matched");
    }
}

#[test]
fn a_fit_compares_angled_relief_to_the_measured_wall_depth() {
    // At the pilaster crest the offset from nominal exceeds 100 mm even though
    // the relief rises only 80 mm from the surrounding wall.
    check_projecting_profile("80 mm pilaster", 60.0, |u| (380.0 - (u - 2000.0).abs()).clamp(0.0, 80.0), true);
    check_projecting_profile("50 mm corbel", 60.0, |u| (u - 1800.0).clamp(0.0, 50.0), true);
    check_projecting_profile("100 mm pilaster", 60.0, |u| (380.0 - (u - 2000.0).abs()).clamp(0.0, 100.0), true);

    // These profiles rise above the surrounding wall by more than 100 mm
    // while their crests are still less than 100 mm from nominal.
    check_projecting_profile("120 mm reconverging pier", -120.0, |u| (120.0 - (u - 2000.0).abs()).max(0.0), false);
    check_projecting_profile("130 mm trapezoid buttress", -35.0, |u| (380.0 - (u - 2000.0).abs()).clamp(0.0, 130.0), false);
}

#[test]
fn a_noisy_square_top_corbel_keeps_the_crest_and_wall_above_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let mut uniform = scan_uniform_from(0x0f1f_2f3f);
    let mut samples = noisy_wall_scan(3000, 5, &mut uniform, |_, _| true);
    // The soffit rises at 45° to a 300 mm flat front and the top drops
    // directly back to the main wall. Scan depth has 3 mm Gaussian noise.
    for [_, y, v] in &mut samples {
        if *v <= 2350.0 {
            *y += (*v - 2000.0).clamp(0.0, 50.0);
        }
    }
    let count = samples.len() as u64;
    let cloud = placed_scan(&mut s, &dir.path().join("corbel.xyz"), samples);
    let fitted = run(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": cloud, "spacing": 125, "reach": 250}));
    let offsets = shape::face_offsets(&s.model, wall_of(&s, id), Face::Exterior);
    for (height, expected) in [(1900.0, 60.0), (2125.0, 110.0), (2250.0, 110.0), (2375.0, 60.0), (2500.0, 60.0)] {
        let measured = offsets(P2(2000.0, height));
        assert!(near(measured, expected, 5.0), "at height {height}: {measured} mm, expected {expected} mm");
    }
    // A fitted control can look right even when the fit discards a full
    // strip of the scan just above the square edge.
    let matched = fitted["matched_points"].as_u64().unwrap();
    assert!(matched * 100 >= count * 99, "{matched} of {count} wall returns: {fitted}");
}

#[test]
fn a_noisy_pilaster_respects_the_projection_boundary() {
    let dir = tempfile::tempdir().unwrap();
    for (rise, flank_run) in [(90, 90), (100, 0), (110, 0)] {
        let mut s = session();
        let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
        let mut uniform = scan_uniform();
        let mut samples = noisy_wall_scan(3000, 5, &mut uniform, |u, _| !(2000.0..=2300.0).contains(&u));
        let wall_count = samples.len() as u64;
        let slope = if flank_run == 0 { f64::INFINITY } else { 1.0 };
        for (station, flank) in [(2000.0, slope), (2300.0, -slope)] {
            add_oblique_scan(&mut samples, &mut uniform, station, flank, 60..=60 + rise, 0..=3000);
        }
        let first = f64::from(2000 + flank_run + 5);
        let last = f64::from(2300 - flank_run - 5);
        let top = noisy_wall_scan(3000, 5, &mut uniform, |u, _| (first..=last).contains(&u));
        samples.extend(top.into_iter().map(|[u, y, v]| [u, y + f64::from(rise), v]));
        let count = samples.len() as u64;
        let cloud = placed_scan(&mut s, &dir.path().join(format!("pilaster-{rise}.xyz")), samples);
        let fitted = run(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": cloud, "spacing": 125, "reach": 250}));
        let w = wall_of(&s, id);
        let offsets = shape::face_offsets(&s.model, w, Face::Exterior);
        for at in [P2(1875.0, 1500.0), P2(2500.0, 1500.0)] {
            let measured = offsets(at);
            assert!(near(measured, 60.0, 3.0), "{rise} mm rise at {at:?}: main wall is {measured} mm");
        }
        let crest = offsets(P2(2125.0, 1500.0));
        let matched = fitted["matched_points"].as_u64().unwrap();
        if rise <= 100 {
            assert!(near(crest, 60.0 + f64::from(rise), 5.0), "{rise} mm rise: fitted crest is {crest} mm");
            assert!(matched * 100 >= count * 97, "{rise} mm rise: {matched} of {count} returns retained");
        } else {
            assert!(near(crest, 60.0, 5.0), "{rise} mm rise: rejected face reaches {crest} mm");
            assert!(
                (wall_count * 99 / 100..=wall_count * 103 / 100).contains(&matched),
                "{rise} mm rise: {matched} matches, wall {wall_count}"
            );
            let controls = &w.shape.exterior.as_ref().unwrap().points().unwrap().points;
            assert!(controls.iter().all(|p| p.at.0 != 2125.0), "{rise} mm rise created a control on the projecting face");
        }
    }
}

#[test]
fn a_fit_keeps_the_crest_and_both_flanks_of_smooth_wall_bowing() {
    let dir = tempfile::tempdir().unwrap();
    for (name, dome) in [("arc", false), ("dome", true)] {
        let rise = |u: f64, v: f64| {
            let along = (u - 2000.0).abs();
            let radius = if dome { along.hypot(v - 1500.0) } else { along };
            if radius < 300.0 { (375.0_f64.powi(2) - radius.powi(2)).sqrt() - 225.0 } else { 0.0 }
        };
        let mut s = session();
        let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
        let mut uniform = scan_uniform();
        let mut samples = noisy_wall_scan(3000, 5, &mut uniform, |_, _| true);
        for [u, y, v] in &mut samples {
            *y += rise(*u, *v);
        }
        let count = samples.len() as u64;
        let cloud = placed_scan(&mut s, &dir.path().join(format!("{name}.xyz")), samples);
        let fitted = run(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": cloud, "spacing": 125, "reach": 250}));
        let offsets = shape::face_offsets(&s.model, wall_of(&s, id), Face::Exterior);
        for at in [
            P2(1500.0, 1500.0),
            P2(1750.0, 1500.0),
            P2(1875.0, 1500.0),
            P2(2000.0, 1250.0),
            P2(2000.0, 1500.0),
            P2(2000.0, 1750.0),
            P2(2125.0, 1500.0),
            P2(2250.0, 1500.0),
            P2(2500.0, 1500.0),
        ] {
            let expected = 60.0 + rise(at.0, at.1);
            let measured = offsets(at);
            assert!(near(measured, expected, 10.0), "{name} at {at:?}: {measured} mm, expected {expected} mm");
        }
        let matched = fitted["matched_points"].as_u64().unwrap();
        assert!(matched * 100 >= count * 99, "{name} retained {matched} of {count} wall returns: {fitted}");
    }
}

#[test]
fn a_fit_takes_the_median_of_every_match_in_the_cell_regardless_of_scan_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let original: Vec<_> = (1954..=2046)
        .step_by(4)
        .flat_map(|u| {
            (1450..=1550).step_by(4).map(move |v| {
                let offset = 60.0 + f64::from(u - 2000) * 0.25 + f64::from(v - 1500) * 0.125;
                [f64::from(u), 150.0 + offset, f64::from(v)]
            })
        })
        .collect();
    let count = original.len();
    let reversed: Vec<_> = original.iter().rev().copied().collect();
    let mut reencoded = reversed.clone();
    // This return shifts the imported scan's origin but lies outside the wall.
    reencoded.push([5100.0, 210.0, 1500.0]);
    for (name, samples) in [("original", original), ("reversed", reversed), ("reencoded", reencoded)] {
        let mut s = session();
        let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
        let cloud = placed_scan(&mut s, &dir.path().join(format!("{name}.xyz")), samples);
        let fitted = run(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": cloud, "spacing": 125, "reach": 250}));
        assert_eq!(fitted["matched_points"], count, "{name}");
        let w = wall_of(&s, id);
        let controls = &w.shape.exterior.as_ref().unwrap().points().unwrap().points;
        assert_eq!(controls.len(), 1, "{name}");
        assert_eq!(controls[0].at, P2(2000.0, 1500.0), "{name}");
        // The middle offsets are exactly 59.75 and 60.25 mm in each scan.
        assert_eq!(controls[0].z, 60.0, "{name}");
    }
}

#[test]
fn a_fit_uses_the_larger_plinth_when_the_upper_wall_has_more_points() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let mut uniform = scan_uniform();
    // The plinth covers 60% of the wall area. The denser upper scan still has more points.
    let mut samples = noisy_wall_scan(3000, 10, &mut uniform, |_, v| v >= 1800.0);
    let plinth = noisy_wall_scan(3000, 20, &mut uniform, |_, v| v < 1800.0);
    assert!(samples.len() > plinth.len());
    samples.extend(plinth.into_iter().map(|[u, y, v]| [u, y + 120.0, v]));
    samples.extend((0..=4000).step_by(10).flat_map(|u| (215..330).step_by(5).map(move |y| [f64::from(u), f64::from(y), 1800.0])));
    let cloud = placed_scan(&mut s, &dir.path().join("plinth.xyz"), samples);
    run(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": cloud, "spacing": 125, "reach": 250}));
    let w = wall_of(&s, id);
    let controls = &w.shape.exterior.as_ref().unwrap().points().unwrap().points;
    for u in [250.0, 1000.0, 2000.0, 3000.0, 3750.0] {
        for v in [250.0, 750.0, 1500.0] {
            let at = P2(u, v);
            let control = controls.iter().find(|p| p.at == at).unwrap_or_else(|| panic!("missing plinth control at {at:?}"));
            assert!(near(control.z, 180.0, 4.0), "plinth control at {at:?} is {} mm", control.z);
        }
    }
    assert!(controls.iter().all(|p| p.at.1 < 1925.0), "authored controls in the sampled upper wall away from the riser");
}

#[test]
fn a_fit_uses_the_nearer_face_at_a_vertical_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let mut uniform = scan_uniform();
    // The projecting face covers 2500 of the 4000 mm wall and has more returns.
    let mut samples = noisy_wall_scan(3000, 10, &mut uniform, |u, _| !(1150.0..=3650.0).contains(&u));
    let lower_count = samples.iter().filter(|[u, _, _]| *u < 1000.0 || *u > 3800.0).count();
    for [u, y, _] in &mut samples {
        *y += 120.0 * ((*u - 1000.0).min(3800.0 - *u) / 150.0).clamp(0.0, 1.0);
    }
    let raised = noisy_wall_scan(3000, 10, &mut uniform, |u, _| (1150.0..=3650.0).contains(&u));
    assert!(raised.len() > lower_count);
    samples.extend(raised.into_iter().map(|[u, y, v]| [u, y + 120.0, v]));
    let cloud = placed_scan(&mut s, &dir.path().join("vertical-step.xyz"), samples);
    run(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": cloud, "spacing": 125, "reach": 250}));
    let w = wall_of(&s, id);
    let controls = &w.shape.exterior.as_ref().unwrap().points().unwrap().points;
    for u in [250.0, 500.0, 750.0, 3875.0, 4000.0] {
        for v in [250.0, 1500.0, 2750.0] {
            let at = P2(u, v);
            let control = controls.iter().find(|p| p.at == at).unwrap_or_else(|| panic!("missing nearer wall control at {at:?}"));
            assert!(near(control.z, 60.0, 4.0), "nearer wall control at {at:?} is {} mm", control.z);
        }
    }
    assert!(
        controls.iter().all(|p| !(1250.0..=3500.0).contains(&p.at.0)),
        "authored controls in the sampled raised surface away from the transitions"
    );
}

#[test]
fn a_fit_rejects_deep_curved_masonry_that_turns_parallel_to_the_wall() {
    // The survey follows a 300 mm radius curve from 60° to parallel with
    // the wall, then continues on the projecting face for the rest of the scan.
    let rise = |u: f64| {
        if u <= 1800.0 {
            return 0.0;
        }
        let sin = (60.0_f64.to_radians().sin() - (u - 1800.0) / 300.0).max(0.0);
        300.0 * ((1.0 - sin * sin).sqrt() - 0.5)
    };
    check_projecting_profile("150 mm curved projection", -60.0, rise, false);
}

#[test]
fn a_fit_rejects_both_faces_of_a_thick_oblique_fin() {
    for (degrees, thickness) in [(45.0_f64, 175.0), (45.0, 200.0), (45.0, 250.0), (60.0, 175.0), (60.0, 250.0)] {
        let angle = degrees.to_radians();
        let far_side = 2000.0 + thickness / angle.sin();
        let (samples, wall_count) = dense_junction_scan(2000.0, Some(far_side), angle.tan(), 1000, 5, 250);
        let (s, id, fitted) = fit_dense_junction_on_short_wall(samples, 250);
        let offsets = shape::face_offsets(&s.model, wall_of(&s, id), Face::Exterior);
        for at in [P2(1900.0, 500.0), P2(2400.0, 500.0), P2(2600.0, 500.0)] {
            let measured = offsets(at);
            assert!(near(measured, 60.0, 3.0), "{degrees}° {thickness} mm fin at {at:?}: {measured} mm, expected 60 mm");
        }
        let matched = fitted["matched_points"].as_u64().unwrap() as usize;
        assert!((wall_count * 99 / 100..=wall_count * 102 / 100).contains(&matched), "{degrees}° {thickness} mm fin: {fitted}");
        assert!(fitted["max_mm"].as_f64().unwrap() < 18.0, "{degrees}° {thickness} mm fin: {fitted}");
    }
}

fn fit_with_clean_reference(s: &mut Session, id: u64, clean: &[[f64; 3]], clutter: Vec<[f64; 3]>, case: &str) {
    let dir = tempfile::tempdir().unwrap();
    let reference = placed_scan(s, &dir.path().join("clean.xyz"), clean.iter().copied());
    let cloud = placed_scan(s, &dir.path().join("combined.xyz"), clean.iter().copied().chain(clutter));
    let expected = fit(s, id, Face::Exterior, reference, false);
    run(s, "undo", json!({}));
    let actual = fit(s, id, Face::Exterior, cloud, false);
    check_fit_against_clean(&expected, &actual, case);
}

fn check_fit_against_clean(expected: &Value, actual: &Value, case: &str) {
    check_matched_against_clean(expected, actual, case);
    let clean_max = expected["max_mm"].as_f64().unwrap();
    let max = actual["max_mm"].as_f64().unwrap();
    assert!(max < clean_max + 4.0, "{case}: {max} mm max residual, clean {clean_max} mm");
}

fn check_matched_against_clean(expected: &Value, actual: &Value, case: &str) {
    let clean_count = expected["matched_points"].as_u64().unwrap();
    let matched = actual["matched_points"].as_u64().unwrap();
    assert!(
        (clean_count * 99 / 100..=clean_count * 105 / 100).contains(&matched),
        "{case}: matched {matched} returns, clean {clean_count}"
    );
}

#[test]
fn a_fit_keeps_the_wall_at_a_splayed_jamb_with_an_abutting_junction() {
    // Shifting the opening vertically moves the splay against different evidence-bin edges.
    for (angle, sill_shift, reaches) in [(45.0_f64, 0, &[140, 150, 250][..]), (60.0, 0, &[140, 150, 250][..]), (45.0, 25, &[140][..])] {
        let dir = tempfile::tempdir().unwrap();
        let mut s = session();
        let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
        run(&mut s, "type", json!({"category": "window", "name": "Opening", "width": 1000, "height": 1400}));
        run(&mut s, "window", json!({"wall": id, "type": "Opening", "offset": 1340, "sill": 800 + sill_shift}));
        let mut uniform = scan_uniform();
        // The modeled opening ends at u=1840. The surveyed jamb splays out to
        // u=2000, where a junction runs the full height of the wall.
        let clean = noisy_wall_scan(3000, 5, &mut uniform, |u, v| u < 2000.0 && !(u > 840.0 && v > 800.0 && v < 2200.0));
        let mut clutter = Vec::new();
        add_oblique_scan(&mut clutter, &mut uniform, 2000.0, 1.0, -95..=59, 805..=2195);
        add_oblique_scan(&mut clutter, &mut uniform, 2000.0, angle.to_radians().tan(), 62..=250, 0..=3000);
        let shift = |[u, n, v]: [f64; 3]| [u, n, v + f64::from(sill_shift)];
        let reference = placed_scan(&mut s, &dir.path().join("clean.xyz"), clean.iter().copied().map(shift));
        let cloud = placed_scan(&mut s, &dir.path().join("combined.xyz"), clean.into_iter().chain(clutter).map(shift));
        // The short reach clips the junction within 100 mm of the measured wall.
        // The jamb still needs to be separated from the wall at that reach.
        for &reach in reaches {
            let case = format!("{angle}° junction at a splayed jamb with sill at {} mm and reach {reach} mm", 800 + sill_shift);
            let params = |cloud| json!({"id": id, "face": "exterior", "cloud": cloud, "reach": reach});
            let expected = run(&mut s, FIT, params(reference));
            run(&mut s, "undo", json!({}));
            let actual = run(&mut s, FIT, params(cloud));
            if sill_shift == 0 {
                check_fit_against_clean(&expected, &actual, &case);
                let offsets = shape::face_offsets(&s.model, wall_of(&s, id), Face::Exterior);
                for at in [P2(1900.0, 500.0), P2(2000.0, 500.0), P2(1900.0, 2500.0), P2(2000.0, 2500.0)] {
                    let measured = offsets(at);
                    assert!(near(measured, 60.0, 3.0), "{case} at {at:?}: {measured} mm, expected 60 mm");
                }
            } else {
                check_matched_against_clean(&expected, &actual, &case);
            }
            run(&mut s, "undo", json!({}));
        }
    }
}

#[test]
fn a_fit_preserves_the_wall_strip_between_two_oblique_fins() {
    let mut s = session();
    let id = short_wall(&mut s);
    let first = 1500.0;
    let far_side = first + 150.0 * std::f64::consts::SQRT_2;
    let second = far_side + 400.0;
    let mut uniform = scan_uniform();
    // Both sides of the first fin and the near side of the second are scanned.
    let clean = noisy_wall_scan(1000, 5, &mut uniform, |u, _| u < first || (far_side..second).contains(&u));
    let mut clutter = Vec::new();
    for station in [first, far_side, second] {
        add_oblique_scan(&mut clutter, &mut uniform, station, 1.0, 62..=250, 0..=1000);
    }
    fit_with_clean_reference(&mut s, id, &clean, clutter, "400 mm visible strip between oblique fins");
    let w = wall_of(&s, id);
    let controls = &w.shape.exterior.as_ref().unwrap().points().unwrap().points;
    for v in [0.0, 500.0, 1000.0] {
        let at = P2(2000.0, v);
        let control =
            controls.iter().find(|p| p.at == at).unwrap_or_else(|| panic!("the visible strip should support a control at {at:?}"));
        assert!(near(control.z, 60.0, 3.0), "visible strip at {at:?}: {} mm, expected 60 mm", control.z);
    }
    assert!(controls.iter().all(|p| p.at.0 < 2500.0), "clutter created controls on the occluded wall: {controls:?}");
    let offsets = shape::face_offsets(&s.model, w, Face::Exterior);
    for at in [P2(1800.0, 250.0), P2(1950.0, 750.0)] {
        let measured = offsets(at);
        assert!(near(measured, 60.0, 3.0), "visible strip at {at:?}: {measured} mm, expected 60 mm");
    }
}

#[test]
fn a_fit_does_not_create_controls_from_a_junction_clipped_at_long_reach() {
    for reach in [500, 1000] {
        let (samples, _) = dense_junction_scan(2000.0, None, 1.0, 1000, 5, reach);
        let (s, id, fitted) = fit_dense_junction_on_short_wall(samples, reach);
        let w = wall_of(&s, id);
        let controls = &w.shape.exterior.as_ref().unwrap().points().unwrap().points;
        for point in controls {
            assert!(point.at.0 < 2500.0, "{reach} mm reach created a control at {:?} with offset {} mm", point.at, point.z);
        }
        let observed = shape::face_offset_at(&s.model, w, Face::Exterior, P2(2000.0, 500.0));
        assert!(near(observed, 60.0, 2.0), "{reach} mm reach: {observed} mm at the junction, expected 60 mm");
        assert!(fitted["max_mm"].as_f64().unwrap() < 18.0, "{reach} mm reach: {fitted}");
    }
}

#[test]
fn a_fit_preserves_a_more_sparsely_sampled_wall_where_it_meets_dense_oblique_masonry() {
    let (samples, wall_count) = dense_junction_scan(2000.0, None, 1.0, 1000, 25, 250);
    let (s, id, fitted) = fit_dense_junction_on_short_wall(samples, 250);
    let offsets = shape::face_offsets(&s.model, wall_of(&s, id), Face::Exterior);
    for at in [P2(1500.0, 500.0), P2(2000.0, 0.0), P2(2000.0, 500.0), P2(2000.0, 1000.0)] {
        let measured = offsets(at);
        assert!(near(measured, 60.0, 6.0), "at {at:?}: {measured} mm, expected 60 mm");
    }
    let matched = fitted["matched_points"].as_u64().unwrap() as usize;
    assert!((wall_count * 99 / 100..=wall_count * 130 / 100).contains(&matched), "{fitted}");
    assert!(fitted["max_mm"].as_f64().unwrap() < 18.0, "{fitted}");
}

#[test]
fn a_fit_leaves_sparse_floor_scan_rows_out_of_the_residual_at_each_control_spacing() {
    for step in [40, 80] {
        let mut s = session();
        let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
        let clean = flat_wall_scan(|_, _| true);
        let mut floor = Vec::new();
        for u in (0..=4000).step_by(step / 2) {
            floor.extend((75..=250).step_by(step).map(|d| [f64::from(u), 150.0 + f64::from(d), 0.0]));
        }
        let sites = [P2(0.0, 0.0), P2(2000.0, 0.0), P2(4000.0, 0.0)];
        check_flat_fit_with_clutter(&mut s, id, clean, floor, &sites, &format!("floor sampled every {step} mm normal to the wall"));
    }
}

#[test]
fn a_fit_preserves_a_leaning_wall_measured_with_noisy_coarse_scan_lines() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let mut seed = 0x1470_u64;
    let mut uniform = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1_u64 << 53) as f64
    };
    let mut samples = Vec::new();
    for u in (0..=4000).step_by(10) {
        for v in (0..=3000).step_by(100).map(f64::from) {
            let gaussian = (-2.0 * uniform().max(f64::MIN_POSITIVE).ln()).sqrt() * (std::f64::consts::TAU * uniform()).cos();
            let noise = (15.0 * gaussian).clamp(-40.0, 40.0);
            samples.push([f64::from(u), 60.0 + v / 10.0 + noise, v]);
        }
    }
    let count = samples.len();
    let cloud = placed_scan(&mut s, &dir.path().join("lean.xyz"), samples);
    let fitted = fit(&mut s, id, Face::Exterior, cloud, false);
    let matched = fitted["matched_points"].as_u64().unwrap() as usize;
    let rms = fitted["rms_mm"].as_f64().unwrap();
    assert!(matched >= count * 9 / 10, "{fitted}");
    assert!((11.0..25.0).contains(&rms), "{fitted}");
    let offsets = shape::face_offsets(&s.model, wall_of(&s, id), Face::Exterior);
    let rise = offsets(P2(2000.0, 2500.0)) - offsets(P2(2000.0, 500.0));
    assert!(near(rise, 200.0, 25.0), "the true lean rises 200 mm in 2 m, fitted {rise} mm");
}

#[test]
fn a_fit_keeps_isolated_scan_observations_on_the_selected_face() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let points = [[0.0, 180.0, 0.0], [1000.0, 240.0, 1500.0], [4000.0, 195.0, 3000.0], [1000.0, -180.0, 1500.0]];
    let cloud = placed_scan(&mut s, &dir.path().join("sparse.xyz"), points);
    let fitted = fit(&mut s, id, Face::Exterior, cloud, false);
    assert_eq!(fitted["matched_points"], 3);
    assert_eq!(fitted["covered_cells"], 3);
    assert!(fitted["max_mm"].as_f64().unwrap() < 0.1, "{fitted}");
    let offsets = shape::face_offsets(&s.model, wall_of(&s, id), Face::Exterior);
    for (at, expected) in [(P2(0.0, 0.0), 30.0), (P2(1000.0, 1500.0), 90.0), (P2(4000.0, 3000.0), 45.0)] {
        assert!(near(offsets(at), expected, 0.1), "at {at:?}");
    }
}

#[test]
fn a_fit_with_invalid_inputs_no_matches_or_negative_layer_thickness_refuses_the_edit() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new();
    run(
        &mut s,
        "type",
        json!({"category": "wall", "name": "Thin Variable Layer", "layers": [
            {"function": "finish", "thickness": 80, "variable": true},
            {"function": "structure", "thickness": 220}
        ]}),
    );
    let id = run(
        &mut s,
        "wall",
        json!({"points": [[0, 0], [4000, 0]], "type": "Thin Variable Layer", "location": "centre", "height": 3000}),
    )["ids"][0]
        .as_u64()
        .unwrap();
    let inward = face_scan(&s, id, Face::Exterior, |_, _| -110.0);
    let near = placed_scan(&mut s, &dir.path().join("too-far-in.xyz"), inward);
    let far = placed_scan(&mut s, &dir.path().join("far-away.xyz"), [[10_000.0, 10_000.0, 0.0], [10_500.0, 10_000.0, 500.0]]);
    let steps = s.undo_len();
    for preview in [true, false] {
        let e = fails(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": near, "preview": preview}));
        assert!(e.contains("variable layer"), "{e}");
        fails(&mut s, FIT, json!({"id": id, "face": "exterior", "cloud": far, "preview": preview}));
    }
    for (key, value) in [
        ("spacing", json!(0)),
        ("spacing", json!(1e-12)),
        ("reach", json!(-10)),
        ("preview", json!("yes")),
        ("cloud", json!(id)),
        ("typo", json!(true)),
    ] {
        let mut p = json!({"id": id, "face": "exterior", "cloud": near});
        p[key] = value;
        fails(&mut s, FIT, p);
    }
    assert_eq!(s.undo_len(), steps);
    assert!(wall_of(&s, id).shape.is_empty());
}
