//! Choose one reference for a stepped wall before classifying individual ledges.
use super::{Crossing, Evidence, MAX_WALL_RELIEF, Orientation, P2, Surface, WALL_SLOPE, bands};

struct Plateaus {
    planes: Vec<Option<Surface>>,
    dominant: Option<Surface>,
    references: Vec<Surface>,
}

struct Support {
    plane: Surface,
    area: usize,
    largest_piece: usize,
    full_height: bool,
    wide: bool,
    at_edge: bool,
}

/// Compare the largest separation across the chart. Two leaning planes can
/// agree at the centre but diverge toward the corners.
fn same_plane(left: Surface, right: Surface, centre: P2) -> bool {
    let delta = left.slope - right.slope;
    let drift = (delta.0 * centre.0).abs() + (delta.1 * centre.1).abs();
    left.depth_gap(&right, centre) + drift <= 0.2 * MAX_WALL_RELIEF
}

/// Only bridge missing measurements and detected crossings. A measured
/// face between two pieces separates them even when their depths agree.
/// Each masked run is scanned at most once in each chart direction.
fn combine_across_gaps(
    chart: &Orientation,
    evidence: &[Evidence],
    detected: &[Option<Crossing>],
    labels: &[usize],
    pieces: &mut [Support],
) {
    if pieces.len() < 2 {
        return;
    }
    let mut parent: Vec<_> = (0..pieces.len()).collect();
    let root = |mut i: usize, parent: &[usize]| {
        while parent[i] != i {
            i = parent[i];
        }
        i
    };
    let centre = P2(0.5 * chart.pitch.0 * chart.columns as f64, 0.5 * chart.pitch.1 * chart.rows as f64);
    let masked = |i: usize| evidence[i].count == 0 || detected[i].is_some();
    for (i, &piece) in labels.iter().enumerate().filter(|&(_, &p)| p != usize::MAX) {
        let row_end = (i / chart.columns + 1) * chart.columns;
        for (stride, end) in [(1, row_end), (chart.columns, labels.len())] {
            let mut j = i + stride;
            if j >= end || !masked(j) {
                continue;
            }
            while j < end && masked(j) {
                j += stride;
            }
            if j >= end || labels[j] == usize::MAX {
                continue;
            }
            let mut a = root(piece, &parent);
            let mut b = root(labels[j], &parent);
            if a == b {
                continue;
            }
            if !same_plane(pieces[a].plane, pieces[b].plane, centre) {
                continue;
            }
            if pieces[a].area < pieces[b].area {
                std::mem::swap(&mut a, &mut b);
            }
            parent[b] = a;
            // Keep each cell's own fit. Only the support for choosing the
            // reference is shared, with the largest piece supplying its plane.
            if pieces[b].largest_piece > pieces[a].largest_piece {
                pieces[a].plane = pieces[b].plane;
                pieces[a].largest_piece = pieces[b].largest_piece;
            }
            pieces[a].area += pieces[b].area;
            pieces[a].full_height |= pieces[b].full_height;
            pieces[a].wide |= pieces[b].wide;
            pieces[a].at_edge |= pieces[b].at_edge;
            pieces[b].area = 0;
        }
    }
}

/// Measure along u, before joining support across occlusions. The chart bins can be
/// 62.5 mm wide and the step can be anywhere inside one. Revisit the projected
/// returns for a contested full-height face, including its side of a mixed bin.
fn measure_strips(chart: &Orientation, labels: &[usize], pieces: &mut [Support], points: impl Iterator<Item = (P2, f64)>) {
    const MIN_WIDTH: f64 = 400.0;
    if pieces.len() < 2 || !pieces.iter().any(|s| s.full_height) {
        return;
    }
    let mut bounds = vec![(f64::INFINITY, f64::NEG_INFINITY); labels.len()];
    let cols = chart.columns;
    for (at, depth) in points {
        let (col, row) = chart.cell(at);
        let i = row * cols + col;
        let mut observe = |j: usize| {
            let Some(s) = pieces.get(labels[j]).filter(|s| s.full_height) else { return };
            let tolerance = (3.0 * s.plane.variance.sqrt()).max(4.0);
            if (s.plane.depth_at(at) - depth).abs() <= tolerance {
                let (lo, hi) = &mut bounds[j];
                *lo = lo.min(at.0);
                *hi = hi.max(at.0);
            }
        };
        if labels[i] != usize::MAX {
            observe(i);
        } else {
            if col > 0 {
                observe(i - 1);
            }
            if col + 1 < cols {
                observe(i + 1);
            }
        }
    }
    // A diagonal strip does not gain width by changing station as it climbs.
    // Count each row once, without spanning any gap between two runs.
    let centre = P2(0.5 * chart.pitch.0 * cols as f64, 0.5 * chart.pitch.1 * chart.rows as f64);
    let mut votes = vec![(0usize, 0usize); pieces.len()];
    let mut widths = vec![0.0_f64; pieces.len()];
    let mut seen = Vec::new();
    for (row, cells) in labels.chunks(cols).enumerate() {
        let mut start = 0;
        for run in cells.chunk_by(|a, b| a == b) {
            let id = run[0];
            if pieces.get(id).is_some_and(|s| s.full_height) {
                let first = row * cols + start;
                let (lo, hi) = bounds[first..first + run.len()]
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(a, b)| (lo.min(a), hi.max(b)));
                widths[id] = widths[id].max(hi - lo);
                seen.push(id);
            }
            start += run.len();
        }
        // Masonry exposed at both ends of a projecting pier or plinth is
        // the surrounding wall. Its plane spans the feature even when
        // little of it is visible on each side. Do not combine their areas.
        let (left, right) = (cells[0], cells[cols - 1]);
        if let (Some(a), Some(b)) = (pieces.get(left), pieces.get(right))
            && a.full_height
            && b.full_height
            && same_plane(a.plane, b.plane, centre)
            && cells.iter().any(|&id| id != left && id != right && id != usize::MAX)
        {
            let span = bounds[row * cols + cols - 1].1 - bounds[row * cols].0;
            widths[left] = widths[left].max(span);
            widths[right] = widths[right].max(span);
        }
        for id in seen.drain(..) {
            let width = std::mem::take(&mut widths[id]);
            if width > 0.0 {
                votes[id].0 += 1;
                votes[id].1 += usize::from(width + 1e-6 >= MIN_WIDTH);
            }
        }
    }
    for (piece, (rows, wide)) in pieces.iter_mut().zip(votes) {
        piece.wide = rows > 0 && 2 * wide >= rows;
    }
}

/// Fit each contiguous patch in the wall chart independently. Voting across
/// absolute depths would split a leaning wall, and a single riser can have
/// more returns than either of the surfaces it separates.
fn plateaus(
    chart: &Orientation,
    evidence: &[Evidence],
    detected: &[Option<Crossing>],
    points: impl Iterator<Item = (P2, f64)>,
) -> Plateaus {
    let mut remaining: Vec<_> = evidence
        .iter()
        .zip(detected)
        .map(|(e, crossing)| {
            // Widely spaced returns can leave just one observation in a cell.
            // Admit these only to an extended, coherent patch (checked below).
            let sparse = e.count > 0 && e.depth_span <= 8.0;
            if crossing.is_some() || !(sparse || chart.covered_cell(e)) {
                return None;
            }
            let surface = Surface::new(e, e.measured_slope());
            (surface.slope.length() <= WALL_SLOPE && surface.variance.sqrt() < 0.2 * MAX_WALL_RELIEF).then_some(surface)
        })
        .collect();
    let mut candidates = Vec::new();
    let mut labels = vec![usize::MAX; evidence.len()];
    let mut cells = Vec::new();
    for seed in 0..remaining.len() {
        if remaining[seed].take().is_none() {
            continue;
        }
        cells.clear();
        cells.push(seed);
        let mut next = 0;
        while next < cells.len() {
            let i = cells[next];
            next += 1;
            let surface = Surface::new(&evidence[i], evidence[i].measured_slope());
            for j in chart.nearby(i, 1) {
                let Some(other) = remaining[j] else { continue };
                if surface.continues(&other, surface.centre) && surface.continues(&other, other.centre) {
                    remaining[j] = None;
                    cells.push(j);
                }
            }
        }
        if !cells.iter().any(|&i| chart.covered_cell(&evidence[i])) {
            // A sparse scan line cannot establish a second wall face.
            let (mut left, mut right) = (chart.columns, 0);
            let (mut bottom, mut top) = (chart.rows, 0);
            for &i in &cells {
                left = left.min(i % chart.columns);
                right = right.max(i % chart.columns);
                bottom = bottom.min(i / chart.columns);
                top = top.max(i / chart.columns);
            }
            if cells.len() < 12 || right - left < 2 || top - bottom < 2 {
                continue;
            }
        }
        let Some(plane) = chart.covered_plane(evidence, &cells) else { continue };
        // A rounded flank can have a shallow tangent near its crest. Require a
        // plane supported across the patch, with deviations comparable to the
        // observed noise within its cells.
        let noise = cells.iter().map(|&i| evidence[i].wall_roughness().powi(2)).sum::<f64>() / cells.len() as f64;
        if plane.slope.length() > WALL_SLOPE || plane.variance > (2.0 * noise).max(4.0) {
            continue;
        }
        let mut area = 0;
        let (mut meets_base, mut meets_top, mut at_edge) = (false, false, false);
        for &i in &cells {
            if Orientation::on_step_plane(plane, &evidence[i]) {
                labels[i] = candidates.len();
                area += 1;
                let (column, row) = (i % chart.columns, i / chart.columns);
                // A floor or soffit can mask one boundary row. A clear row
                // of surrounding masonry still closes an inset there.
                meets_base |= row == 0 || row == 1 && detected[i - chart.columns].is_some();
                meets_top |= row + 1 == chart.rows || row + 2 == chart.rows && detected[i + chart.columns].is_some();
                at_edge |= column == 0 || column + 1 == chart.columns || row == 0 || row + 1 == chart.rows;
            }
        }
        if area > 0 {
            candidates.push(Support { plane, area, largest_piece: area, full_height: meets_base && meets_top, wide: false, at_edge });
        }
    }
    let planes = labels.iter().map(|&label| candidates.get(label).map(|s| s.plane)).collect();
    measure_strips(chart, &labels, &mut candidates, points);
    combine_across_gaps(chart, evidence, detected, &labels, &mut candidates);
    candidates.retain(|s| s.area > 0);
    let largest = candidates.iter().max_by_key(|s| s.area);
    let dominant = largest.map(|s| s.plane);
    let largest = largest.map_or(0, |s| s.area);
    // The largest face always qualifies, including a wall shorter than 400 mm.
    // An inset surrounded by a larger face stays relief even if it is
    // nearer the nominal wall. A join can divide the chart unequally:
    // compare full-height sides at least 400 mm wide, and shorter boundary patches
    // when they have more than half the support of the largest face.
    let references = candidates
        .into_iter()
        .filter(|s| s.area == largest || if s.full_height { s.wide } else { s.at_edge && s.area * 2 > largest })
        .map(|s| s.plane)
        .collect();
    Plateaus { planes, dominant, references }
}

/// A ledge narrower than two bins may have no pure bin between its two
/// risers. Look for an observed strip of returns at a common depth in the
/// shared cell. A lone return or the mean of a whole riser cannot supply it.
fn ledge(e: &Evidence, main: Surface) -> Option<Surface> {
    let tolerance = (3.0 * main.variance.sqrt()).max(4.0);
    let cells = e.subcells.as_ref()?;
    let rise = |index: usize| {
        let cell = &cells[index];
        if cell.count < super::MIN_WALL_ANCHOR_RETURNS {
            return None;
        }
        let (at, depth) = cell.mean();
        let offset = depth - main.depth_at(at);
        (offset.abs() > tolerance && offset.abs() <= MAX_WALL_RELIEF).then_some(offset)
    };
    // A strip on an inclined flank can run along a contour of constant
    // depth. Require agreement in both directions across a 2×2 patch.
    let rise = (0..3)
        .flat_map(|row| (0..3).map(move |col| 4 * row + col))
        .filter_map(|i| {
            let mut offsets = [rise(i)?, rise(i + 1)?, rise(i + 4)?, rise(i + 5)?];
            offsets.sort_unstable_by(f64::total_cmp);
            (offsets[3] - offsets[0] <= tolerance).then_some((offsets[1] + offsets[2]) * 0.5)
        })
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))?;
    Some(Surface { offset: main.offset + rise, ..main })
}

/// Horizontal courses spanning the wall are compared by area. At other
/// steps, including vertical changes of wall, use the face nearest the
/// model. Compare both planes at the same station and height on a lean.
pub(super) fn classify(
    chart: &Orientation,
    evidence: &[Evidence],
    detected: &[Option<Crossing>],
    projecting: &[bool],
    buffer: &mut [bool],
    surfaces: &mut [Option<Surface>],
    points: impl Iterator<Item = (P2, f64)>,
) -> Vec<bool> {
    let mut hidden = vec![false; evidence.len()];
    let Plateaus { mut planes, dominant, references } = plateaus(chart, evidence, detected, points);
    let band = bands::select(chart, evidence, detected, &mut planes);
    let Some(axis) = band.or(dominant) else { return hidden };
    // A sloping shoulder can extrapolate through the nominal origin, despite
    // lying far away where it was measured. Only compare parallel levels.
    let parallel = |p: &Surface| {
        let mismatch = (p.slope - axis.slope).length() * chart.pitch.0.min(chart.pitch.1);
        let tolerance = (3.0 * (axis.variance + p.variance).sqrt()).max(4.0);
        let drift = (p.slope - axis.slope).dot(p.centre - axis.centre).abs();
        mismatch <= tolerance && drift <= 2.0 * tolerance
    };
    for plane in &mut planes {
        *plane = plane.filter(parallel);
    }
    let centre = P2(0.5 * chart.pitch.0 * chart.columns as f64, 0.5 * chart.pitch.1 * chart.rows as f64);
    let nearest = || references.into_iter().filter(parallel).min_by(|a, b| a.depth_at(centre).abs().total_cmp(&b.depth_at(centre).abs()));
    let main = band.or_else(nearest).unwrap_or(axis);
    let deep = |p: Surface| p.depth_gap(&main, p.centre) > MAX_WALL_RELIEF + 0.5 / super::EVIDENCE_SCALE;
    if !planes.iter().flatten().copied().any(deep) {
        return hidden;
    }
    let accepted = |i: usize| {
        let e = &evidence[i];
        if e.count == 0 {
            return None;
        }
        if Orientation::on_step_plane(main, e) { Some(main) } else { planes[i].filter(|p| !deep(*p)) }
    };
    for (i, e) in evidence.iter().enumerate().filter(|(_, e)| e.count != 0) {
        if let Some(level) = accepted(i) {
            if projecting[i] || buffer[i] || surfaces[i].is_some() {
                surfaces[i] = Some(level);
                buffer[i] = false;
            }
            continue;
        }
        let at = e.chart();
        if planes[i].is_some_and(deep) {
            hidden[i] = true;
            continue;
        }
        let adjacent_deep = chart.nearby(i, 1).any(|j| planes[j].is_some_and(deep));
        let tolerance = (3.0 * main.variance.sqrt()).max(4.0);
        let mixed = e.wall_roughness() > tolerance;
        let farthest = (e.min_depth - main.depth_at(at)).abs().max((e.min_depth + e.depth_span - main.depth_at(at)).abs());
        if !adjacent_deep && !projecting[i] {
            // Both treads of a shallow step can share this cell with the
            // riser. Include both measured levels, even if a single fitted
            // slope through the riser cuts short of the tread on either side.
            if mixed
                && farthest <= MAX_WALL_RELIEF + tolerance
                && chart.nearby(i, 1).any(|j| evidence[j].count > 0 && Orientation::on_step_plane(main, &evidence[j]))
                && let Some(level) = chart.nearby(i, 1).filter_map(accepted).find(|p| {
                    let (a, b) = (p.depth_at(at), main.depth_at(at));
                    (a - b).abs() > 2.0 * tolerance
                        && e.min_depth <= a.min(b) + tolerance
                        && e.min_depth + e.depth_span >= a.max(b) - tolerance
                })
            {
                surfaces[i] = Some(main.span(level, at));
                buffer[i] = false;
            }
            continue;
        }
        // Keep only returns supported by an adjoining shallow face at a
        // mixed riser. Never extend the reference through an occlusion.
        let near = chart
            .nearby(i, 1)
            .filter_map(accepted)
            .min_by(|a, b| (a.depth_at(at) - e.depth()).abs().total_cmp(&(b.depth_at(at) - e.depth()).abs()));
        let near = if adjacent_deep
            && mixed
            && let Some(shelf) = ledge(e, main)
        {
            Some(near.map_or(shelf, |other| other.span(shelf, at)))
        } else {
            near
        };
        let near = near.or_else(|| {
            let at_wall = (e.min_depth - tolerance..=e.min_depth + e.depth_span + tolerance).contains(&main.depth_at(at));
            (at_wall && mixed && chart.nearby(i, 2).any(|j| accepted(j).is_some())).then_some(main)
        });
        if let Some(near) = near {
            surfaces[i] = Some(near);
            buffer[i] = false;
        } else {
            hidden[i] = true;
        }
    }
    hidden
}
