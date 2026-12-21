use super::*;
use crate::cloud::{Cloud, Scan};
use crate::engine::Session;
use crate::model::{Guid, SplitLine};
use crate::walls::shape::{face_offset_at, face_point_with_offset};

const OPTIONS: Options = Options { spacing: 500.0, reach: 400.0, smooth: false };

#[test]
fn grid_interval_count_is_stable_across_micron_endpoint_rounding() {
    assert_eq!(GridAxis::new(4000.0, 500.0).count(), 9);
    assert_eq!(GridAxis::new(4000.001, 500.0).count(), 9);
    assert_eq!(GridAxis::new(4000.01, 500.0).count(), 10);
}

#[test]
fn orientation_preserves_an_inclined_scan_line_and_is_invariant_to_scan_order() {
    let size = P2(1000.0, 1000.0);
    let inclined: Vec<_> = (0..60).map(|i| (P2(f64::from(i), 500.0), -42.0 + f64::from(i) * 2.0)).collect();
    let upright: Vec<_> = (13..=27).flat_map(|u| (0..=10).map(move |v| (P2(f64::from(u) * 25.0, f64::from(v) * 25.0), 42.0))).collect();
    let floor: Vec<_> = (13..=27).flat_map(|u| (15..=40).map(move |n| (P2(f64::from(u) * 25.0, 0.0), f64::from(n) * 5.0))).collect();
    let points: Vec<_> = inclined.iter().chain(&upright).chain(&floor).copied().collect();
    let initial = orientation::Orientation::measure(size, points.iter().copied());
    let permuted = points.iter().step_by(2).chain(points.iter().skip(1).step_by(2).rev()).copied();
    let reordered = orientation::Orientation::measure(size, permuted);
    assert!(inclined.iter().chain(&upright).all(|&(uv, offset)| initial.accepts(uv, offset)));
    assert!(floor.iter().all(|&(uv, offset)| !initial.accepts(uv, offset)));
    assert!(points.iter().all(|&(uv, offset)| initial.accepts(uv, offset) == reordered.accepts(uv, offset)));
}

#[test]
fn orientation_uses_wall_return_spread_within_a_row_of_anchor_bins() {
    let wall = [(467.0, 898.0, -28.3), (536.0, 902.0, -27.1), (600.0, 900.0, -28.5)].into_iter().flat_map(|(u, v, offset)| {
        [-10.0, 0.0, 10.0].into_iter().flat_map(move |du| [-20.0, 0.0, 20.0].into_iter().map(move |dv| (P2(u + du, v + dv), offset)))
    });
    let soffit = (510..=550).step_by(10).flat_map(|u| (-60..=200).step_by(4).map(move |n| (P2(f64::from(u), 985.0), f64::from(n))));
    let chart = P2(520.0, 985.0);
    let orientation = orientation::Orientation::measure(P2(1000.0, 1000.0), wall.chain(soffit));
    assert!(orientation.accepts(chart, -27.0));
    assert!(!orientation.accepts(chart, -4.0));
}

fn check_dense_diagonal_junction(angle: f64, noise_scale: f64, max_distance: f64) {
    let size = P2(1000.0, 1000.0);
    let centre = size * 0.5;
    let (sin, cos) = angle.to_radians().sin_cos();
    let across = P2(cos, sin);
    let tangent = P2(-sin, cos);
    let mut wall = Vec::new();
    let mut junction = Vec::new();
    let noise = |i: i32, j: i32| noise_scale * f64::from((17 * i + 37 * j).rem_euclid(11) - 5);
    for u in (0..=1000).step_by(5) {
        for v in (0..=1000).step_by(5) {
            let at = P2(f64::from(u), f64::from(v));
            if (at - centre).dot(across) < 0.0 {
                wall.push((at, 60.0 + noise(u, v)));
            }
        }
    }
    // A 45° plane hides the wall beyond the diagonal junction. Only the
    // returns within the search distance enter the orientation analysis.
    for depth in (62..=250).step_by(2) {
        for along in (-750..=750).step_by(5) {
            let at = centre + across * f64::from(depth - 60) + tangent * f64::from(along);
            let offset = f64::from(depth) + noise(depth, along);
            if (0.0..=size.0).contains(&at.0) && (0.0..=size.1).contains(&at.1) && offset <= 250.0 {
                junction.push((at, offset));
            }
        }
    }
    let fit = orientation::Orientation::measure(size, wall.iter().chain(&junction).copied());
    let retained = wall.iter().filter(|&&(at, n)| fit.accepts(at, n)).count();
    assert!(retained * 100 >= 99 * wall.len(), "{angle}° kept {retained} of {} wall returns", wall.len());
    let max_leak = junction.iter().filter(|&&(at, n)| fit.accepts(at, n)).map(|&(_, n)| (n - 60.0).abs()).fold(0.0, f64::max);
    assert!(max_leak < max_distance, "{angle}° junction retained a return {max_leak} mm from the wall");
}

#[test]
fn a_dense_diagonal_junction_cannot_supply_a_second_wall_face() {
    for angle in [30.0, 75.0] {
        check_dense_diagonal_junction(angle, 1.0, 18.0);
    }
}

#[test]
fn a_dense_noisy_diagonal_junction_keeps_the_wall_returns() {
    // The eleven depth errors have about 9.5 mm standard deviation.
    for angle in [30.0, 45.0] {
        check_dense_diagonal_junction(angle, 3.0, 36.0);
    }
}

#[test]
fn orientation_preserves_both_steep_flanks_of_a_shallow_wall_ridge() {
    let size = P2(1000.0, 500.0);
    let mut wall = Vec::new();
    for u in (0_i32..=1000).step_by(5) {
        for v in (0_i32..=500).step_by(5) {
            let noise = f64::from((17 * u + 37 * v).rem_euclid(11) - 5);
            // Both 45° flanks rise 80 mm from the wall's +60 mm surface.
            let offset = 60.0 + f64::from((80 - (u - 500).abs()).max(0)) + noise;
            wall.push((P2(f64::from(u), f64::from(v)), offset));
        }
    }
    let fit = orientation::Orientation::measure(size, wall.iter().copied());
    for (lo, hi) in [(0.0, 1000.0), (420.0, 500.0), (500.0, 580.0)] {
        let returns = wall.iter().filter(|&&(at, _)| (lo..=hi).contains(&at.0));
        let retained = returns.clone().filter(|&&(at, n)| fit.accepts(at, n)).count();
        let total = returns.count();
        assert!(retained * 100 >= 99 * total, "stations {lo}–{hi} mm kept {retained} of {total} wall returns");
    }
}

fn shallow_ridge_returns(across: P2, half_width: f64, noise_scale: f64) -> Vec<(P2, f64)> {
    let sample = |u: i32, v: i32| {
        let at = P2(f64::from(u), f64::from(v));
        let distance = (at - P2(500.0, 500.0)).dot(across).abs();
        let depth = 60.0 + 80.0 * (1.0 - distance / half_width).max(0.0);
        let noise = f64::from((17 * u + 37 * v).rem_euclid(11) - 5) * noise_scale;
        (at, depth + noise)
    };
    (0..=1000).step_by(5).flat_map(|u| (0..=1000).step_by(5).map(move |v| sample(u, v))).collect()
}

#[test]
fn a_shallow_ridge_preserves_wall_returns_and_rejects_distant_depths() {
    let size = P2(1000.0, 1000.0);
    let points = shallow_ridge_returns(P2(1.0, 0.0), 100.0, 0.6);
    let fit = orientation::Orientation::measure(size, points.iter().copied());
    let retained = points.iter().filter(|&&(at, depth)| fit.accepts(at, depth)).count();
    assert!(retained * 200 >= points.len() * 199, "kept {retained} of {} ridge returns", points.len());
    assert!(fit.accepts(P2(470.0, 500.0), 116.0));
    assert!(!fit.accepts(P2(470.0, 500.0), 200.0));
}

#[test]
fn a_shallow_ridge_keeps_its_crest_when_rotated_or_noisy() {
    let size = P2(1000.0, 1000.0);
    let diagonal = std::f64::consts::FRAC_1_SQRT_2;
    for (across, noise_scale) in [(P2(diagonal, diagonal), 0.6), (P2(1.0, 0.0), 3.0)] {
        let points = shallow_ridge_returns(across, 80.0, noise_scale);
        let fit = orientation::Orientation::measure(size, points.iter().copied());
        let crest = points.iter().filter(|&&(at, _)| (at - size * 0.5).dot(across).abs() <= 40.0);
        let retained = crest.clone().filter(|&&(at, depth)| fit.accepts(at, depth)).count();
        let total = crest.count();
        assert!(retained * 100 >= 99 * total, "{across:?} with noise scale {noise_scale}: kept {retained} of {total} crest returns");
    }
}

#[test]
fn orientation_keeps_returns_on_both_sides_of_a_shallow_square_top_corbel() {
    let size = P2(1000.0, 3000.0);
    let sample = |u: i32, v: i32| {
        // Jitter the scan grid and vary the depth independently of the profile.
        let u_at = (f64::from(u) + f64::from((123 * u + 177 * v) % 29) / 60.0).min(size.0);
        let v_at = (f64::from(v) + f64::from((187 * u + 149 * v) % 31) / 64.0).min(size.1);
        let rise = if v_at <= 2350.0 { (v_at - 2000.0).clamp(0.0, 50.0) } else { 0.0 };
        let noise = f64::from((17 * u + 37 * v).rem_euclid(11) - 5);
        (P2(u_at, v_at), 60.0 + rise + noise)
    };
    let points: Vec<_> = (0..=1000).step_by(5).flat_map(|u| (0..=3000).step_by(5).map(move |v| sample(u, v))).collect();
    let fit = orientation::Orientation::measure(size, points.iter().copied());
    for (lo, hi) in [(2050.0, 2300.0), (2350.0, 2375.0), (2375.0, 2437.5)] {
        let returns = points.iter().filter(|&&(at, _)| lo < at.1 && at.1 < hi);
        let retained = returns.clone().filter(|&&(at, depth)| fit.accepts(at, depth)).count();
        let total = returns.count();
        assert!(retained * 100 >= 99 * total, "heights {lo}–{hi} mm: kept {retained} of {total} returns");
    }
}

#[test]
fn narrow_rounded_crests_survive_changes_in_heading_and_grid_position() {
    let size = P2(1600.0, 1200.0);
    for (heading, shift) in [(0.0_f64, 0.0), (0.0, 9.0), (45.0, 27.0)] {
        let (sin, cos) = heading.to_radians().sin_cos();
        let centre = P2(800.0 + shift, 600.0);
        let samples = (0..=1600).step_by(5).flat_map(|u: i32| {
            (0..=1200).step_by(5).map(move |v| {
                let at = P2(f64::from(u), f64::from(v));
                let across = (at - centre).dot(P2(cos, sin));
                let rise = 150.0 * (-across.powi(2) / 20_000.0).exp();
                let noise = f64::from((17 * u + 37 * v).rem_euclid(11) - 5);
                (at, 60.0 + rise + noise, rise)
            })
        });
        let fit = orientation::Orientation::measure(size, samples.clone().map(|(at, depth, _)| (at, depth)));
        let crest = samples.filter(|&(_, _, rise)| rise > 125.0);
        let accepted = crest.clone().filter(|&(at, depth, _)| fit.accepts(at, depth)).count();
        let total = crest.count();
        assert!(accepted * 100 >= 99 * total, "{heading} degrees, shift {shift} mm: kept {accepted} of {total} crest returns");
    }
}

#[test]
fn a_vertical_step_selects_the_face_nearest_the_model() {
    let size = P2(4000.0, 1000.0);
    for (profile, start, run, rise) in [("rounded", 1250.0, 300.0, 150.0), ("linear", 1900.0, 150.0, 110.0)] {
        let sin = 60.0_f64.to_radians().sin();
        let end = start + if profile == "rounded" { run * sin } else { run };
        // The raised face is larger in both profiles and covers more than half
        // the chart in the rounded profile. Its depth is +90 or +50 mm while
        // the lower face stays at -60 mm.
        assert!(size.0 - end > start);
        let points = (0..=4000).step_by(5).flat_map(|u: i32| {
            (0..=1000).step_by(10).map(move |v| {
                let at = P2(f64::from(u), f64::from(v));
                let height = if at.0 <= start {
                    0.0
                } else if profile == "rounded" {
                    let sin = (sin - (at.0 - start) / run).max(0.0);
                    run * ((1.0 - sin * sin).sqrt() - 0.5)
                } else {
                    rise * ((at.0 - start) / run).min(1.0)
                };
                let noise = 0.6 * f64::from((17 * u + 37 * v).rem_euclid(11) - 5);
                (at, -60.0 + height + noise)
            })
        });
        let fit = orientation::Orientation::measure(size, points.clone());
        let lower_is_nearer = profile == "rounded";
        let expected = points.clone().filter(|&(at, _)| if lower_is_nearer { at.0 < start - 125.0 } else { at.0 > end });
        let rejected = points.filter(|&(at, _)| if lower_is_nearer { at.0 > end } else { at.0 < start - 125.0 });
        let retained = expected.clone().filter(|&(at, depth)| fit.accepts(at, depth)).count();
        let total = expected.count();
        assert!(retained * 100 >= 95 * total, "{profile} step kept {retained} of {total} returns on the nearer face");
        assert!(rejected.filter(|&(at, depth)| fit.accepts(at, depth)).count() == 0, "{profile} step kept returns on the farther face");
    }
}

#[test]
fn a_rotated_planar_step_and_curved_junction_select_different_wall_faces() {
    let size = P2(1600.0, 1200.0);
    let centre = size * 0.5;
    let angle = 45.0_f64.to_radians();
    let axis = P2(angle.cos(), angle.sin());
    for (profile, height, run) in [("planar step", 110.0, 150.0), ("curved junction", 200.0, 200.0)] {
        let curved = profile == "curved junction";
        let samples = (0..=1600).step_by(5).flat_map(|u: i32| {
            (0..=1200).step_by(5).map(move |v| {
                let at = P2(f64::from(u), f64::from(v));
                let distance = axis.dot(at - centre) - 30.0;
                let rise = if curved {
                    run * (1.0 - (distance / run).clamp(-1.0, 0.0).powi(2)).sqrt()
                } else {
                    height * ((distance + run) / run).clamp(0.0, 1.0)
                };
                let noise = 0.6 * f64::from((17 * u + 37 * v).rem_euclid(11) - 5);
                let base = -60.0 + 0.03 * (at.0 - centre.0) - 0.02 * (at.1 - centre.1);
                (at, base + rise + noise, rise)
            })
        });
        let fit = orientation::Orientation::measure(size, samples.clone().map(|(at, depth, _)| (at, depth)));
        let mut lower = (0, 0);
        let mut raised = (0, 0);
        for (at, depth, rise) in samples {
            let face = if rise < 0.01 {
                &mut lower
            } else if rise >= height - 0.01 {
                &mut raised
            } else {
                continue;
            };
            face.0 += usize::from(fit.accepts(at, depth));
            face.1 += 1;
        }
        // The raised flat face covers more chart area in both surveys.
        assert!(raised.1 > lower.1);
        let (expected, rejected) = if curved { (lower, raised) } else { (raised, lower) };
        assert!(expected.0 * 100 >= 99 * expected.1, "{profile}: kept {} of {} returns on the expected face", expected.0, expected.1);
        assert!(rejected.0 * 100 <= rejected.1, "{profile}: kept {} of {} returns on the other face", rejected.0, rejected.1);
    }
}

#[test]
fn a_square_step_can_fall_exactly_between_evidence_cells() {
    let size = P2(1000.0, 500.0);
    for (width, height) in [(625.0, 110.0), (250.0, 110.0), (625.0, 100.0), (625.0, 80.0)] {
        let points = (0..200).flat_map(|u| {
            (0..100).map(move |v| {
                let at = P2(2.0 + f64::from(u) * 5.0, 2.0 + f64::from(v) * 5.0);
                let raised = (125.0..125.0 + width).contains(&at.0);
                (at, if raised { 60.0 + height } else { 60.0 })
            })
        });
        let fit = orientation::Orientation::measure(size, points.clone());
        for (at, depth) in points {
            assert_eq!(fit.accepts(at, depth), height <= 100.0 || depth == 60.0, "{width} mm wide, {height} mm rise at {at:?}");
        }
    }
}

#[test]
fn an_unrelated_crossing_does_not_hide_a_square_step() {
    let size = P2(4000.0, 500.0);
    let mut wall = (0..4000)
        .step_by(5)
        .flat_map(|u| (0..500).step_by(5).map(move |v| (P2(f64::from(u) + 2.5, f64::from(v) + 2.5), if u < 1500 { 60.0 } else { 200.0 })));
    let mut crossing =
        (60..260).step_by(2).flat_map(|d| (100..350).step_by(2).map(move |v| (P2(650.0 + f64::from(d - 60), f64::from(v)), f64::from(d))));
    let fit = orientation::Orientation::measure(size, wall.clone().chain(crossing.clone()));
    assert!(wall.all(|(at, depth)| fit.accepts(at, depth) == (at.0 < 1500.0)));
    // At its attachment the crossing shares the retained wall plane.
    assert!(crossing.all(|(at, depth)| depth < 80.0 || !fit.accepts(at, depth)));
}

fn planar_returns(
    width: std::ops::Range<i32>,
    height: std::ops::Range<i32>,
    depth: f64,
    spacing: usize,
) -> impl Iterator<Item = (P2, f64)> + Clone {
    let half_step = spacing as i32 / 2;
    (width.start + half_step..width.end)
        .step_by(spacing)
        .flat_map(move |u| (height.start + half_step..height.end).step_by(spacing).map(move |v| (P2(f64::from(u), f64::from(v)), depth)))
}

fn check_horizontal_bands(bands: &[(i32, i32, usize)], reference: usize) {
    let width = 1200;
    let height: i32 = bands.iter().map(|&(height, _, _)| height).sum();
    let mut points = Vec::new();
    let mut bottom = 0;
    for (i, &(height, rise, spacing)) in bands.iter().enumerate() {
        let top = bottom + height;
        points.extend(planar_returns(0..width, bottom..top, 60.0 + f64::from(rise), spacing));
        if let Some(&(_, next_rise, _)) = bands.get(i + 1) {
            let riser = rise.min(next_rise) + 5..rise.max(next_rise);
            points.extend(
                (0..width)
                    .step_by(10)
                    .flat_map(|u| riser.clone().step_by(5).map(move |rise| (P2(f64::from(u), f64::from(top)), 60.0 + f64::from(rise)))),
            );
        }
        bottom = top;
    }
    let fit = orientation::Orientation::measure(P2(f64::from(width), f64::from(height)), points.into_iter());
    let mut bottom = 0;
    for (i, &(height, rise, spacing)) in bands.iter().enumerate() {
        let top = bottom + height;
        // Check the planar interiors separately from mixed cells at each riser.
        let interior = f64::from(bottom + 75)..f64::from(top - 75);
        for (at, depth) in planar_returns(0..width, bottom..top, 60.0 + f64::from(rise), spacing).filter(|(at, _)| interior.contains(&at.1))
        {
            assert_eq!(fit.accepts(at, depth), i == reference, "bands {bands:?}, {rise} mm rise at {at:?}");
        }
        bottom = top;
    }
}

#[test]
fn a_full_width_plinth_selects_the_larger_face() {
    for (height, reference) in [(1200, 1), (1560, 0), (1800, 0)] {
        check_horizontal_bands(&[(height, 120, 10), (3000 - height, 0, 10)], reference);
    }
}

#[test]
fn a_full_width_plinth_keeps_its_area_priority_at_joining_walls() {
    let size = P2(1200.0, 3000.0);
    let joins: [&[f64]; 3] = [&[2.0], &[1198.0], &[2.0, 1198.0]];
    for sign in [-1.0, 1.0] {
        let plinth = 180.0 * sign;
        let wall = planar_returns(0..1200, 0..1800, plinth, 10).chain(planar_returns(0..1200, 1800..3000, 60.0 * sign, 10));
        let riser =
            (0..1200).step_by(10).flat_map(|u| (65..180).step_by(5).map(move |depth| (P2(f64::from(u), 1800.0), f64::from(depth) * sign)));
        for stations in joins {
            let adjoining = stations.iter().flat_map(|&u| {
                (0..3000)
                    .step_by(10)
                    .flat_map(move |v| (65..250).step_by(5).map(move |depth| (P2(u, f64::from(v)), f64::from(depth) * sign)))
            });
            let fit = orientation::Orientation::measure(size, wall.clone().chain(riser.clone()).chain(adjoining));
            for (at, depth) in wall.clone() {
                if (100.0..1100.0).contains(&at.0) && (at.1 - 1800.0).abs() >= 100.0 {
                    assert_eq!(fit.accepts(at, depth), depth == plinth, "joins at {stations:?}, {depth} mm depth at {at:?}");
                }
            }
        }
    }
}

#[test]
fn a_partial_width_plinth_selects_the_face_nearest_the_model() {
    let size = P2(2000.0, 2000.0);
    // The plinth covers 60% of the wall area, with measured wall at both ends.
    let planes = planar_returns(0..2000, 0..2000, 60.0, 10).map(|(at, depth)| {
        let raised = (250.0..1750.0).contains(&at.0) && at.1 < 1600.0;
        (at, if raised { 180.0 } else { depth })
    });
    let risers = (65..180).step_by(5).flat_map(|depth| {
        let depth = f64::from(depth);
        let top = (250..1750).step_by(10).map(move |u| (P2(f64::from(u), 1600.0), depth));
        let sides = (0..1600).step_by(10).flat_map(move |v| [250.0, 1750.0].into_iter().map(move |u| (P2(u, f64::from(v)), depth)));
        top.chain(sides)
    });
    let fit = orientation::Orientation::measure(size, planes.clone().chain(risers));
    for (at, depth) in planes {
        // Check the planar interiors separately from mixed cells at each riser.
        if (at.1 - 1600.0).abs() >= 75.0 && (at.0 - 250.0).abs() >= 75.0 && (at.0 - 1750.0).abs() >= 75.0 {
            assert_eq!(fit.accepts(at, depth), depth == 60.0, "{depth} mm depth at {at:?}");
        }
    }
}

#[test]
fn a_stack_of_horizontal_bands_selects_the_largest_face_and_breaks_ties_by_depth() {
    for ([bottom, middle, top], reference) in [([40, 30, 30], 0), ([45, 10, 45], 2), ([50, 30, 20], 0), ([30, 40, 30], 1)] {
        check_horizontal_bands(&[(bottom * 30, 240, 10), (middle * 30, 120, 10), (top * 30, 0, 10)], reference);
    }
}

#[test]
fn a_plinth_sampling_density_does_not_determine_its_area() {
    for upper_spacing in [20, 40] {
        check_horizontal_bands(&[(1200, 120, 5), (1800, 0, upper_spacing)], 1);
        check_horizontal_bands(&[(1800, 120, 5), (1200, 0, upper_spacing)], 0);
    }
}

#[test]
fn a_stepped_pier_measures_each_rise_from_the_wall_face() {
    let size = P2(1600.0, 500.0);
    for rise in [60, 90] {
        let faces = [
            (0..500, 60.0, true),
            (500..650, f64::from(60 + rise), true),
            (650..950, f64::from(60 + 2 * rise), false),
            (950..1100, f64::from(60 + rise), true),
            (1100..1600, 60.0, true),
        ];
        let planes = faces.iter().flat_map(|(width, depth, _)| planar_returns(width.clone(), 0..500, *depth, 5));
        let risers = [(500, 60), (650, 60 + rise), (950, 60 + rise), (1100, 60)].into_iter().flat_map(|(u, base)| {
            (0..500)
                .step_by(10)
                .flat_map(move |v| (base + 5..base + rise).step_by(5).map(move |depth| (P2(f64::from(u), f64::from(v)), f64::from(depth))))
        });
        let fit = orientation::Orientation::measure(size, planes.chain(risers));
        for (width, depth, expected) in faces {
            let interior = width.start + 40..width.end - 40;
            for (at, depth) in planar_returns(interior, 0..500, depth, 5) {
                assert_eq!(fit.accepts(at, depth), expected, "{rise} mm risers, {depth} mm depth at {at:?}");
            }
        }
    }
}

#[test]
fn horizontal_bands_use_measured_area_and_preserve_a_narrow_middle_course() {
    // Each 62.5 mm row is sampled at ten heights, with a clear step at the row boundary.
    for (rows, lower, middle, missing, expected) in [(49, 25, 0, 0, 300.0), (50, 26, 1, 0, 300.0), (48, 26, 0, 5, 60.0)] {
        let size = P2(1250.0, f64::from(rows) * 62.5);
        let returns = (0..200).flat_map(|x| {
            (0..10 * rows).filter_map(move |y| {
                let raised = y < 10 * lower;
                // Five unobserved columns in the longer course make its measured area smaller.
                if raised && (7..7 + missing).contains(&(x / 10)) {
                    return None;
                }
                let depth = if raised {
                    300.0
                } else if y < 10 * (lower + middle) {
                    180.0
                } else {
                    60.0
                };
                Some((P2((f64::from(x) + 0.5) * 6.25, (f64::from(y) + 0.5) * 6.25), depth))
            })
        });
        let fit = orientation::Orientation::measure(size, returns);
        for (at, depth) in [(P2(300.0, 300.0), 300.0), (P2(300.0, 2700.0), 60.0)] {
            assert_eq!(fit.accepts(at, depth), depth == expected, "{rows} rows, {missing} missing columns at {at:?}");
        }
        if middle != 0 {
            let at = P2(300.0, (f64::from(lower) + 0.5) * 62.5);
            assert!(!fit.accepts(at, 180.0), "kept the narrow middle course at {at:?}");
        }
    }
}

#[test]
fn a_horizontal_step_does_not_hide_a_smooth_bow_in_the_main_face() {
    let size = P2(4000.0, 3000.0);
    let points = planar_returns(0..4000, 0..3000, 60.0, 10).map(|(at, base)| {
        let radius = (at - P2(2000.0, 2000.0)).length();
        let bow = 75.0 * (1.0 + (std::f64::consts::PI * (radius / 750.0).min(1.0)).cos());
        (at, if at.1 < 750.0 { base + 120.0 } else { base + bow })
    });
    let fit = orientation::Orientation::measure(size, points.clone());
    for (at, depth) in points {
        if at.1 < 650.0 || at.1 > 850.0 {
            assert_eq!(fit.accepts(at, depth), at.1 > 850.0, "depth {depth} at {at:?}");
        }
    }
}

#[test]
fn the_nearer_face_wins_at_a_sparse_vertical_step() {
    let points = planar_returns(0..2000, 0..1000, 60.0, 40).map(|(at, base)| (at, if at.0 < 750.0 { base } else { base + 120.0 }));
    let fit = orientation::Orientation::measure(P2(2000.0, 1000.0), points.clone());
    for (at, depth) in points {
        assert_eq!(fit.accepts(at, depth), depth == 60.0, "depth {depth} at {at:?}");
    }
}

#[test]
fn the_wall_wins_over_a_narrow_full_height_vertical_step() {
    // The edge strips occupy only 5% of the chart. The centre strip has wall on both sides.
    for (width, height, start, near, far) in [(5000, 500, 0, -55.0, 60.0), (5000, 500, 0, 55.0, -60.0), (4000, 3000, 1500, 60.0, 180.0)] {
        let size = P2(f64::from(width), f64::from(height));
        let strip = f64::from(start)..f64::from(start + 250);
        let points = planar_returns(0..width, 0..height, far, 10).map(|(at, depth)| (at, if strip.contains(&at.0) { near } else { depth }));
        let fit = orientation::Orientation::measure(size, points.clone());
        for (at, depth) in points {
            assert_eq!(fit.accepts(at, depth), depth == far, "strip at {start} mm, {depth} mm depth at {at:?}");
        }
    }
}

#[test]
fn a_full_height_vertical_step_requires_400_mm_of_measured_width() {
    let size = P2(4000.0, 1000.0);
    let (near, wall) = (10.0, 120.0);
    for (start, width, keeps_near) in [
        (1517, 250, false),
        (1517, 399, false),
        (1517, 400, true),
        (1517, 450, true),
        (0, 399, false),
        (0, 400, true),
        (3601, 399, false),
        (3600, 400, true),
    ] {
        let end = start + width;
        let strip = f64::from(start)..=f64::from(end);
        let faces = planar_returns(0..4000, 0..1000, wall, 10).map(|(at, depth)| (at, if strip.contains(&at.0) { near } else { depth }));
        // The regular scan spacing alone cannot distinguish 399 mm from 400 mm. Sample both planar
        // endpoints as well as the square risers at the internal edges.
        let endpoints = [start, end].into_iter().flat_map(|u| (5..1000).step_by(10).map(move |v| (P2(f64::from(u), f64::from(v)), near)));
        let riser_stations = [start, end].into_iter().filter(|&u| 0 < u && u < 4000);
        let risers = riser_stations.clone().flat_map(|u| {
            (10..1000)
                .step_by(20)
                .flat_map(move |v| (25..=105).step_by(20).map(move |depth| (P2(f64::from(u), f64::from(v)), f64::from(depth))))
        });
        let fit = orientation::Orientation::measure(size, faces.clone().chain(endpoints).chain(risers));
        for (at, depth) in faces {
            // Check the two planar interiors independently of the acceptance filter at the riser.
            if riser_stations.clone().all(|u| (at.0 - f64::from(u)).abs() > 75.0) {
                assert_eq!(
                    fit.accepts(at, depth),
                    (depth == near) == keeps_near,
                    "{width} mm strip at {start} mm, {depth} mm depth at {at:?}"
                );
            }
        }
    }
}

#[test]
fn an_enclosed_patch_keeps_the_surrounding_wall_as_reference() {
    let size = P2(4000.0, 3000.0);
    for (depth, alternate_depth, start, width) in [
        (60.0, -55.0, 1000.0, 500.0),
        (-60.0, 55.0, 1000.0, 250.0),
        (60.0, -55.0, 1000.0, 190.0),
        (60.0, 175.0, 1000.0, 250.0),
        (60.0, -55.0, 1000.0, 900.0),
        (60.0, -55.0, 1000.0, 1000.0),
        (60.0, -55.0, 500.0, 2000.0),
    ] {
        let inside = |at: P2, inset: f64| {
            let span = start + inset..start + width - inset;
            span.contains(&at.0) && span.contains(&at.1)
        };
        let points =
            planar_returns(0..4000, 0..3000, depth, 10).map(|(at, wall)| (at, if inside(at, 0.0) { alternate_depth } else { wall }));
        let fit = orientation::Orientation::measure(size, points.clone());
        for (at, measured) in points {
            if inside(at, 30.0) {
                assert!(!fit.accepts(at, measured), "{width} mm patch at {alternate_depth} mm kept a return at {at:?}");
            } else if !inside(at, -75.0) {
                assert!(fit.accepts(at, measured), "{width} mm patch at {alternate_depth} mm hid the {depth} mm wall at {at:?}");
            }
        }
    }
}

const WIDE_DOORWAY: std::ops::Range<f64> = 500.0..2000.0;

fn doorway_contains(at: P2, stations: &std::ops::Range<f64>, inset: f64) -> bool {
    (stations.start + inset..stations.end - inset).contains(&at.0) && at.1 < 2200.0 - inset
}

#[test]
fn a_floor_level_doorway_keeps_the_surrounding_wall_as_reference() {
    let size = P2(4000.0, 3000.0);
    for (case, doorway, shadow, crossing, lean, (right_lean, right_offset)) in [
        ("narrow doorway", &(1500.0..2500.0), 0.0..0.0, false, 0.0, (0.0, 0.0)),
        ("continuous wall", &WIDE_DOORWAY, 0.0..0.0, false, 0.0, (0.0, 0.0)),
        ("shadow gap", &WIDE_DOORWAY, 2400.0..2600.0, false, 0.0, (0.0, 0.0)),
        ("crossing wall", &WIDE_DOORWAY, 2490.0..2510.0, true, 0.0, (0.0, 0.0)),
        ("shadow gap in a leaning wall", &WIDE_DOORWAY, 2400.0..2600.0, false, 0.02, (0.0, 0.0)),
        ("right lean 0.002", &WIDE_DOORWAY, 2400.0..2600.0, false, 0.0, (0.002, 0.0)),
        ("right lean 0.004", &WIDE_DOORWAY, 2400.0..2600.0, false, 0.0, (0.004, 0.0)),
        ("right lean 0.008", &WIDE_DOORWAY, 2400.0..2600.0, false, 0.0, (0.008, 0.0)),
        ("right offset 3 mm", &WIDE_DOORWAY, 2400.0..2600.0, false, 0.0, (0.0, 3.0)),
        ("right offset 6 mm", &WIDE_DOORWAY, 2400.0..2600.0, false, 0.0, (0.0, 6.0)),
    ] {
        let points = planar_returns(0..4000, 0..3000, 60.0, 10).filter(|(at, _)| !shadow.contains(&at.0)).map(|(at, base)| {
            let rise = at.1 - 1500.0;
            let wall = base + lean * rise + if at.0 >= 2600.0 { right_offset + right_lean * rise } else { 0.0 };
            (at, if doorway_contains(at, doorway, 0.0) { wall - 115.0 } else { wall })
        });
        let adjoining = (0..3000)
            .step_by(10)
            .filter(|_| crossing)
            .flat_map(|v| (65..250).step_by(5).map(move |d| (P2(2500.0, f64::from(v)), f64::from(d))));
        let fit = orientation::Orientation::measure(size, points.clone().chain(adjoining));
        for (at, depth) in points {
            if doorway_contains(at, doorway, 150.0) {
                assert!(!fit.accepts(at, depth), "{case}: kept the doorway inset at {at:?}");
            } else if !doorway_contains(at, doorway, -150.0) && (!crossing || (at.0 - 2500.0).abs() > 150.0) {
                assert!(fit.accepts(at, depth), "{case}: rejected the surrounding wall at {at:?}");
            }
        }
    }
}

#[test]
fn a_sloped_patch_between_wall_depths_does_not_hide_the_wall() {
    let size = P2(4000.0, 3000.0);
    let patch = |at: P2, inset: f64| (2050.0 + inset..2350.0 - inset).contains(&at.0) && (2400.0 + inset..2900.0 - inset).contains(&at.1);
    let points = planar_returns(0..4000, 0..3000, 60.0, 10).filter(|(at, _)| !(2400.0..2600.0).contains(&at.0)).map(|(at, base)| {
        let depth = if doorway_contains(at, &WIDE_DOORWAY, 0.0) {
            -55.0
        } else if patch(at, 0.0) {
            // Extrapolate this plane to the chart centre and its depth is between the two wall pieces.
            61.0 + 0.3 * (at.0 - 2000.0)
        } else if at.0 >= 2600.0 {
            62.0
        } else {
            base
        };
        (at, depth)
    });
    let fit = orientation::Orientation::measure(size, points.clone());
    for (at, depth) in points {
        if doorway_contains(at, &WIDE_DOORWAY, 150.0) {
            assert!(!fit.accepts(at, depth), "kept the doorway inset at {at:?}");
        } else if !doorway_contains(at, &WIDE_DOORWAY, -150.0) && !patch(at, -150.0) {
            assert!(fit.accepts(at, depth), "rejected the surrounding wall at {at:?}");
        }
    }
}

#[test]
fn two_disjoint_partial_edge_strips_keep_the_wall_between_them() {
    let size = P2(4000.0, 3000.0);
    let strip = |at: P2, inset: f64| at.1 < 700.0 - inset && at.0 < 3000.0 - inset || at.1 >= 2300.0 + inset && at.0 > 1000.0 + inset;
    let points = planar_returns(0..4000, 0..3000, 60.0, 10).map(|(at, wall)| (at, if strip(at, 0.0) { -55.0 } else { wall }));
    let fit = orientation::Orientation::measure(size, points.clone());
    for (at, depth) in points {
        if strip(at, 150.0) {
            assert!(!fit.accepts(at, depth), "kept a partial edge strip at {at:?}");
        } else if !strip(at, -150.0) {
            assert!(fit.accepts(at, depth), "rejected the wall at {at:?}");
        }
    }
}

#[test]
fn a_recess_and_an_edge_patch_with_the_same_area_have_different_references() {
    let size = P2(2000.0, 2000.0);
    // Both patches have more than half the area of the surrounding wall.
    // The second reaches an edge. A single clear row above and below
    // the final, taller recess distinguishes it from a full-height slot.
    for (left, bottom, width, height, reference) in
        [(375.0, 375.0, 1250.0, 1250.0, 60.0), (0.0, 375.0, 1250.0, 1250.0, -55.0), (875.0, 62.5, 250.0, 1875.0, 60.0)]
    {
        let points = planar_returns(0..2000, 0..2000, 60.0, 10).map(|(at, wall)| {
            let inside = (left..left + width).contains(&at.0) && (bottom..bottom + height).contains(&at.1);
            (at, if inside { -55.0 } else { wall })
        });
        let fit = orientation::Orientation::measure(size, points.clone());
        for (at, depth) in points {
            assert_eq!(fit.accepts(at, depth), depth == reference, "patch at ({left}, {bottom}), {depth} mm depth at {at:?}");
        }
    }
}

#[test]
fn a_single_cell_can_cover_a_wall_ledge_and_deep_front() {
    let points = planar_returns(0..1000, 0..500, 60.0, 3).map(|(at, base)| {
        let rise = if at.0 < 516.0 {
            0.0
        } else if at.0 < 547.0 {
            60.0
        } else {
            120.0
        };
        (at, base + rise)
    });
    let fit = orientation::Orientation::measure(P2(1000.0, 500.0), points.clone());
    for (at, depth) in points {
        assert_eq!(fit.accepts(at, depth), depth <= 120.0, "depth {depth} at {at:?}");
    }
}

#[test]
fn a_noisy_wall_with_an_overlapping_oblique_return_keeps_both_sides() {
    let mut seed = 0x1234567_u64;
    let mut uniform = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1_u64 << 53) as f64
    };
    let mut points = Vec::new();
    for x in (0..=4000).step_by(10) {
        for y in (0..=3000).step_by(10) {
            let at = P2((f64::from(x) + 0.5 * uniform()).min(4000.0), (f64::from(y) + 0.5 * uniform()).min(3000.0));
            let noise = 2.0 * (-2.0 * uniform().max(1e-12).ln()).sqrt() * (std::f64::consts::TAU * uniform()).cos();
            if !(1940.0..2000.0).contains(&at.0) {
                points.push((at, 60.0 + noise));
            }
        }
    }
    let wall = points.len();
    // A crossing covers some of the masonry without replacing the wall beyond it.
    for depth in (62..=250).step_by(5).map(f64::from) {
        for y in (0..=3000).step_by(10) {
            points.push((P2(1940.0 + depth, (f64::from(y) + uniform()).min(3000.0)), depth));
        }
    }
    let fit = orientation::Orientation::measure(P2(4000.0, 3000.0), points.iter().copied());
    let retained = points[..wall].iter().filter(|&&(at, depth)| fit.accepts(at, depth)).count();
    assert!(retained * 100 >= 99 * wall, "retained {retained} of {wall} wall returns");
    assert!(points[wall..].iter().all(|&(at, depth)| depth < 80.0 || !fit.accepts(at, depth)));
}

#[test]
fn orientation_keeps_returns_without_enough_samples_to_resolve_a_step() {
    let size = P2(4000.0, 3000.0);
    let empty = orientation::Orientation::measure(size, std::iter::empty());
    assert!(empty.accepts(P2(10.0, 10.0), 60.0));

    let sparse = planar_returns(0..4000, 0..3000, 60.0, 200).map(|(at, depth)| (at, if at.0 < 1000.0 { depth + 120.0 } else { depth }));
    let fit = orientation::Orientation::measure(size, sparse.clone());
    for (at, depth) in sparse {
        assert!(fit.accepts(at, depth), "rejected sparse return at {at:?} with depth {depth}");
    }

    let point = (P2(5.0, 5.0), 60.0);
    let single = orientation::Orientation::measure(P2(100.0, 100.0), std::iter::once(point));
    assert!(single.accepts(point.0, point.1));
}

#[test]
fn a_recess_surrounded_by_a_scan_gap_keeps_the_wall_as_reference() {
    let recess = |at: P2, inset: f64| {
        let span = 1000.0 + inset..2000.0 - inset;
        span.contains(&at.0) && span.contains(&at.1)
    };
    let points = planar_returns(0..4000, 0..3000, 60.0, 10)
        .filter(|&(at, _)| !recess(at, -200.0) || recess(at, 0.0))
        .map(|(at, depth)| (at, if recess(at, 0.0) { -55.0 } else { depth }));
    let fit = orientation::Orientation::measure(P2(4000.0, 3000.0), points.clone());
    for (at, depth) in points {
        if !recess(at, -350.0) {
            assert!(fit.accepts(at, depth), "rejected wall beyond the gap at {at:?}");
        } else if recess(at, 150.0) {
            assert!(!fit.accepts(at, depth), "kept the recessed plane at {at:?}");
        }
    }
}

#[test]
fn a_recess_at_a_joined_corner_keeps_the_wall_as_reference() {
    let recess = |at: P2, inset: f64| (inset..1800.0 - inset).contains(&at.0) && (600.0 + inset..2400.0 - inset).contains(&at.1);
    let points = planar_returns(0..4000, 0..3000, 60.0, 10).map(|(at, depth)| (at, if recess(at, 0.0) { -55.0 } else { depth }));
    let adjoining = (0..3000).step_by(10).flat_map(|v| (65..250).step_by(5).map(move |d| (P2(2.0, f64::from(v)), f64::from(d))));
    let fit = orientation::Orientation::measure(P2(4000.0, 3000.0), points.clone().chain(adjoining));
    for (at, depth) in points {
        if at.0 > 150.0 && !recess(at, -150.0) {
            assert!(fit.accepts(at, depth), "rejected wall away from the recess and corner at {at:?}");
        } else if recess(at, 150.0) {
            assert!(!fit.accepts(at, depth), "kept the recessed plane at {at:?}");
        }
    }
}

#[test]
fn a_vertical_step_with_equal_faces_keeps_the_nearer_face() {
    let points = planar_returns(0..4000, 0..3000, 60.0, 10).map(|(at, depth)| (at, if at.0 < 2000.0 { -55.0 } else { depth }));
    let fit = orientation::Orientation::measure(P2(4000.0, 3000.0), points.clone());
    for (at, depth) in points {
        if (at.0 - 2000.0).abs() > 150.0 {
            assert_eq!(fit.accepts(at, depth), depth == -55.0, "depth {depth} at {at:?}");
        }
    }
}

#[test]
fn a_full_width_plinth_stays_the_reference_with_a_recess_above_it() {
    let recess = |at: P2, inset: f64| (1500.0 + inset..2500.0 - inset).contains(&at.0) && (2100.0 + inset..2700.0 - inset).contains(&at.1);
    let points = planar_returns(0..4000, 0..3000, 60.0, 10).map(|(at, depth)| {
        let depth = if at.1 < 1800.0 {
            180.0
        } else if recess(at, 0.0) {
            -55.0
        } else {
            depth
        };
        (at, depth)
    });
    let riser = (0..4000).step_by(10).flat_map(|u| (65..180).step_by(5).map(move |d| (P2(f64::from(u), 1800.0), f64::from(d))));
    let fit = orientation::Orientation::measure(P2(4000.0, 3000.0), points.clone().chain(riser));
    for (at, depth) in points {
        if (at.1 - 1800.0).abs() > 150.0 && (!recess(at, -150.0) || recess(at, 150.0)) {
            assert_eq!(fit.accepts(at, depth), depth == 180.0, "depth {depth} at {at:?}");
        }
    }
}

fn wall() -> (Session, Id, PointCloud) {
    wall_of_length(1000)
}

fn wall_of_length(length: i32) -> (Session, Id, PointCloud) {
    let mut s = Session::new();
    let result =
        s.execute("wall", &serde_json::json!({"points": [[1200, 900], [1200 + length, 900]], "height": 1000, "base_offset": 75})).unwrap();
    let id = result["ids"][0].as_u64().unwrap();
    let placement = PointCloud {
        cloud: "scan".into(),
        level: s.model.guid(100001),
        at: P2(1750.0, 1200.0),
        offset: 211.0,
        angle: 90.0,
        transparency: 0,
        visible: true,
    };
    (s, id, placement)
}

fn scan(s: &mut Session, placement: &PointCloud, world: &[[f64; 3]]) {
    let place = s.model.cloud_place(placement);
    let [x, y, z] = place([0.0; 3]);
    // The test placement is rotated 90 degrees about its origin.
    let points = world.iter().map(|[a, b, c]| [(b - y) as f32, (x - a) as f32, (c - z) as f32]).collect();
    let scan = Scan { origin: [0.0; 3], points, colours: None, intensity: None, read: world.len() };
    let m = s.model_mut();
    if m.clouds.insert(placement.cloud.clone(), Cloud::new("scan", scan).unwrap()).is_none() {
        m.insert(Element::PointCloud(placement.clone()));
    }
}

#[test]
fn the_only_face_of_a_300_mm_wall_still_fits_a_clean_scan() {
    let (mut s, id, pc) = wall_of_length(300);
    let wall = s.model.wall(id).unwrap();
    let points: Vec<_> = planar_returns(0..300, 0..1000, 35.0, 10)
        .map(|(at, depth)| face_point_with_offset(&s.model, wall, Face::Exterior, at, depth))
        .collect();
    scan(&mut s, &pc, &points);
    let result = fit(&s.model, "wall", id, Face::Exterior, &pc, OPTIONS).unwrap();
    assert_eq!(result.matched_points, points.len());
    assert_eq!(result.covered_cells, result.total_cells);
    assert!(!result.shape.points.is_empty());
    assert!(result.shape.points.iter().all(|p| (p.z - 35.0).abs() < 1e-8));
    assert!(result.max_mm < 1e-8);
}

#[test]
fn fits_the_placed_scan_and_measures_all_matched_points_on_both_wall_sides() {
    let (mut s, id, pc) = wall();
    let wall = s.model.wall(id).unwrap();
    let sample = |face, u, v, d| face_point_with_offset(&s.model, wall, face, P2(u, v), d);
    let mut points = Vec::new();
    for u in [0.0, 500.0, 1000.0] {
        for v in [0.0, 500.0, 1000.0] {
            for d in [31.0, 35.0, 39.0] {
                points.push(sample(Face::Exterior, u, v, d));
            }
            points.push(sample(Face::Interior, u, v, -17.0));
            points.push(sample(Face::Exterior, u, v, 500.0));
        }
    }
    points.push(sample(Face::Exterior, -10.0, 500.0, 35.0));
    points.push(sample(Face::Exterior, 500.0, 1100.0, 35.0));
    scan(&mut s, &pc, &points);

    let fit_side = |s: &Session, f| fit(&s.model, "wall", id, f, &pc, OPTIONS).unwrap();
    let ext = fit_side(&s, Face::Exterior);
    let int = fit_side(&s, Face::Interior);

    assert_eq!((ext.matched_points, ext.covered_cells, ext.total_cells), (27, 9, 9));
    assert!((ext.rms_mm - (32.0_f64 / 3.0).sqrt()).abs() < 1e-8);
    assert!((ext.max_mm - 4.0).abs() < 1e-8);
    assert!(ext.shape.points.iter().all(|p| (p.z - 35.0).abs() < 1e-8));
    assert_eq!(int.matched_points, 9);
    assert!(int.shape.points.iter().all(|p| (p.z + 17.0).abs() < 1e-8));

    s.execute("flip", &serde_json::json!({"ids": [id]})).unwrap();
    let flipped = fit_side(&s, Face::Interior);
    assert_eq!(flipped.matched_points, ext.matched_points);
    assert!((flipped.rms_mm - ext.rms_mm).abs() < 1e-8);
    for p in ext.shape.points {
        assert!(flipped.shape.points.iter().any(|q| q.at.dist(P2(1000.0 - p.at.0, p.at.1)) < 1e-8 && (q.z - p.z).abs() < 1e-8));
    }
}

#[test]
fn samples_only_supported_cells_and_preserves_existing_controls_and_splits() {
    let (mut s, id, pc) = wall();
    let wall = s.model.wall(id).unwrap();
    let sample = |u, v, d| face_point_with_offset(&s.model, wall, Face::Exterior, P2(u, v), d);
    let unmatched = ShapePoint { at: P2(900.0, 900.0), z: 50.0, id: 100099, guid: Guid::default() };
    let existing = ShapePoint { at: P2(500.5, 500.0), z: 20.0, id: 100098, guid: Guid::default() };
    let crease = SplitLine { a: P2(0.0, 0.0), b: existing.at, id: 100097, guid: Guid::default() };
    let points: Vec<_> = (0..256).map(|n| sample(480.0 + f64::from(n) / 10.0, 500.0, if n % 17 == 0 { 180.0 } else { 42.0 })).collect();
    let Some(Element::Wall(w)) = s.model_mut().elements.get_mut(id) else { panic!("no test wall") };
    w.shape.exterior = Some(FaceShape::Points(Shape { points: vec![existing.clone(), unmatched.clone()], lines: vec![crease.clone()] }));
    scan(&mut s, &pc, &points);
    let result = fit(&s.model, "wall", id, Face::Exterior, &pc, OPTIONS).unwrap();
    assert_eq!((result.matched_points, result.covered_cells, result.total_cells), (256, 1, 9));
    assert_eq!(result.shape.points, vec![ShapePoint { z: 42.0, ..existing }, unmatched]);
    assert_eq!(result.shape.lines, vec![crease]);
    assert!(result.rms_mm > 20.0 && result.max_mm > 130.0);

    let mut reversed = points;
    reversed.reverse();
    scan(&mut s, &pc, &reversed);
    let reversed = fit(&s.model, "wall", id, Face::Exterior, &pc, OPTIONS).unwrap();
    assert_eq!(reversed.shape, result.shape);
    assert!((reversed.rms_mm - result.rms_mm).abs() < 1e-8);
}

#[test]
fn reports_deviation_against_the_chosen_surface_between_controls() {
    let (mut s, id, pc) = wall();
    let w = s.model.wall(id).unwrap();
    let sample = |u, v, d| face_point_with_offset(&s.model, w, Face::Exterior, P2(u, v), d);
    let points = [sample(500.0, 500.0, 90.0), sample(400.0, 500.0, 90.0), sample(600.0, 500.0, 90.0)];
    scan(&mut s, &pc, &points);
    let faceted = fit(&s.model, "wall", id, Face::Exterior, &pc, OPTIONS).unwrap();
    let smooth = fit(&s.model, "wall", id, Face::Exterior, &pc, Options { smooth: true, ..OPTIONS }).unwrap();
    assert_eq!(faceted.shape, smooth.shape);
    assert!(smooth.max_mm < faceted.max_mm - 0.1);

    let mut candidate = s.model.wall(id).unwrap().clone();
    candidate.shape.exterior = Some(FaceShape::Smooth(smooth.shape));
    let residual = |u| 90.0 - face_offset_at(&s.model, &candidate, Face::Exterior, P2(u, 500.0));
    let [a, b] = [400.0, 600.0].map(residual);
    assert!((smooth.rms_mm - ((a * a + b * b) / 3.0).sqrt()).abs() < 1e-8);
}

#[test]
fn a_corner_control_already_snapped_by_the_surface_keeps_its_identity() {
    let (mut s, id, pc) = wall();
    let point = face_point_with_offset(&s.model, s.model.wall(id).unwrap(), Face::Exterior, P2(0.0, 0.0), 30.0);
    let existing = ShapePoint { at: P2(0.8, 0.8), z: 20.0, id: 100098, guid: Guid::default() };
    let Some(Element::Wall(w)) = s.model_mut().elements.get_mut(id) else { panic!("no test wall") };
    w.shape.exterior = Some(FaceShape::Points(Shape { points: vec![existing.clone()], lines: vec![] }));
    scan(&mut s, &pc, &[point]);

    let result = fit(&s.model, "wall", id, Face::Exterior, &pc, OPTIONS).unwrap();
    assert_eq!(result.shape.points, vec![ShapePoint { z: 30.0, ..existing }]);
}

#[test]
fn a_refit_keeps_an_existing_offset_within_roundoff() {
    let (mut s, id, pc) = wall();
    let at = P2(500.0, 500.0);
    let point = face_point_with_offset(&s.model, s.model.wall(id).unwrap(), Face::Exterior, at, 42.0);
    let existing = ShapePoint { at, z: 42.0_f64.next_up(), ..ShapePoint::default() };
    let Some(Element::Wall(w)) = s.model_mut().elements.get_mut(id) else { panic!("no test wall") };
    w.shape.exterior = Some(FaceShape::Points(Shape { points: vec![existing.clone()], lines: vec![] }));
    scan(&mut s, &pc, &[point]);

    let result = fit(&s.model, "wall", id, Face::Exterior, &pc, OPTIONS).unwrap();
    assert_eq!(result.shape.points, vec![existing]);
}

#[test]
fn rejects_empty_and_oversized_fits_and_excludes_scan_points_inside_window_holes() {
    let (mut s, id, pc) = wall();
    let point = |s: &Session| face_point_with_offset(&s.model, s.model.wall(id).unwrap(), Face::Exterior, P2(500.0, 950.0), 0.0);
    let inside = point(&s);
    scan(&mut s, &pc, &[inside]);
    let measured_zero = fit(&s.model, "wall", id, Face::Exterior, &pc, OPTIONS).unwrap();
    assert_eq!(measured_zero.covered_cells, 1);
    assert_eq!(measured_zero.shape.points, vec![ShapePoint { at: P2(500.0, 1000.0), z: 0.0, ..ShapePoint::default() }]);
    let oversized = fit(&s.model, "wall", id, Face::Exterior, &pc, Options { spacing: 10.0, ..OPTIONS }).unwrap_err();
    assert!(oversized.contains("grid"));

    s.execute("window", &serde_json::json!({"wall": id, "offset": 500.0, "type": "Fixed 600 x 900", "sill": 900.0})).unwrap();
    let missing = fit(&s.model, "wall", id, Face::Exterior, &pc, OPTIONS).unwrap_err();
    assert!(missing.contains("no scan points"), "{missing}");
}
