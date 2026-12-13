//! Full-length horizontal bands in the measured wall chart.

use super::{Crossing, Evidence, MAX_WALL_RELIEF, Orientation, P2, Surface, WALL_SLOPE};

/// A band needs evidence at both ends and across most of each chart row.
/// Short interruptions can come from an intersecting wall or pier.
const SEAM_STATIONS: usize = 8;
const MIN_BAND_ROWS: usize = 2;
const MIN_STEP: f64 = 20.0;
const MAX_ROW_NOISE: f64 = 18.0;

#[derive(Clone, Copy)]
struct Row {
    index: usize,
    covered: usize,
    height: f64,
    depth: f64,
    along: f64,
    rise: Option<f64>,
    variance: f64,
}

struct Sample {
    col: usize,
    at: P2,
    depth: f64,
    rise: Option<f64>,
    variance: f64,
}

fn median(values: &mut Vec<f64>, samples: impl Iterator<Item = f64>) -> Option<f64> {
    values.clear();
    values.extend(samples);
    let mid = values.len() / 2;
    (!values.is_empty()).then(|| *values.select_nth_unstable_by(mid, f64::total_cmp).1)
}

fn profile(
    chart: &Orientation,
    index: usize,
    evidence: &[Evidence],
    detected: &[Option<Crossing>],
    scratch: &mut Vec<f64>,
    samples: &mut Vec<Sample>,
) -> Option<Row> {
    let columns = chart.columns;
    let left_crosses = detected[0].is_some();
    let right_crosses = detected[columns - 1].is_some();
    samples.clear();
    for (col, (e, crossing)) in evidence.iter().zip(detected).enumerate() {
        if e.count == 0 || crossing.is_some() {
            continue;
        }
        let slope = e.measured_slope();
        let variance = e.residual_variance(slope);
        let count = f64::from(e.count);
        let slope_error = (variance / e.scatters()[0].max(count)).sqrt();
        if slope.length() <= WALL_SLOPE + 3.0 * slope_error && variance.sqrt() <= MAX_ROW_NOISE {
            let rise = (e.squares[1] >= (0.125 * chart.pitch.1).powi(2) * count).then_some(slope.1);
            samples.push(Sample { col, at: e.chart(), depth: e.depth(), rise, variance });
        }
    }
    let end_strip = (columns / SEAM_STATIONS).max(1);
    let station = |samples: &[Sample], scratch: &mut Vec<f64>| {
        Some(P2(median(scratch, samples.iter().map(|e| e.at.0))?, median(scratch, samples.iter().map(|e| e.depth))?))
    };
    // At an adjoining wall, take the end measurement one bin farther in.
    // This leaves a station on narrow charts with a one-bin end strip.
    let left_limit = end_strip + usize::from(left_crosses);
    let right_limit = columns - end_strip - usize::from(right_crosses);
    let left = station(&samples[..samples.partition_point(|e| e.col < left_limit)], scratch)?;
    let right = station(&samples[samples.partition_point(|e| e.col < right_limit)..], scratch)?;
    let mid_u = 0.5 * columns as f64 * chart.pitch.0;
    let along = (right.1 - left.1) / (right.0 - left.0);
    if along.abs() > WALL_SLOPE || !along.is_finite() {
        return None;
    }
    let adjusted = |e: &Sample| e.depth - along * (e.at.0 - mid_u);
    let depth = median(scratch, samples.iter().map(adjusted))?;
    let residual = |e: &Sample| (adjusted(e) - depth).abs();
    let tolerance = (2.5 * median(scratch, samples.iter().map(residual))?).clamp(8.0, MAX_ROW_NOISE);
    let supported = || samples.iter().filter(|e| residual(e) <= tolerance);
    let mut cells = supported();
    let first = cells.next()?;
    let (mut last, mut count) = (first.col, 1);
    let (mut height, mut variance) = (first.at.1, first.variance);
    for e in cells {
        count += 1;
        last = e.col;
        height += e.at.1;
        variance += e.variance;
    }
    // At 40 mm spacing a chart cell can hold a single return. Coherent
    // measurements across the row still establish the footprint.
    let end_matches = |e: &Evidence, crosses: bool| {
        crosses || e.count == 0 || (e.depth() - depth - along * (e.chart().0 - mid_u)).abs() <= 0.3 * MAX_WALL_RELIEF
    };
    let observable_columns = columns - usize::from(left_crosses) - usize::from(right_crosses);
    if count * 4 < observable_columns * 3
        || first.col > 1
        || last + 2 < columns
        || !end_matches(&evidence[0], left_crosses)
        || !end_matches(&evidence[columns - 1], right_crosses)
    {
        return None;
    }
    let rise = median(scratch, supported().filter_map(|e| e.rise));
    Some(Row { index, covered: count, height: height / count as f64, depth, along, rise, variance: variance / count as f64 })
}

/// Each coherent row contributes equally to the face fit, independent of sampling density.
#[derive(Clone, Copy)]
struct BandFit {
    first: Row,
    last: Row,
    count: f64,
    covered: usize,
    height: f64,
    depth: f64,
    along: f64,
    variance: f64,
    height_scatter: f64,
    height_depth: f64,
}

impl BandFit {
    fn new(row: Row) -> Self {
        Self {
            first: row,
            last: row,
            count: 1.0,
            covered: row.covered,
            height: row.height,
            depth: row.depth,
            along: row.along,
            variance: row.variance,
            height_scatter: 0.0,
            height_depth: 0.0,
        }
    }

    fn rise(&self) -> Option<f64> {
        if self.height_scatter > 0.0 { Some(self.height_depth / self.height_scatter) } else { self.first.rise }
    }

    fn extend(&mut self, row: Row, chart: &Orientation) -> bool {
        let dv = row.height - self.height;
        let dn = row.depth - self.depth;
        let tolerance = (2.0 * (self.variance + row.variance).sqrt()).clamp(6.0, 12.0);
        let direction = self.rise().or(row.rise);
        let slope = P2(self.along, direction.unwrap_or(dn / dv));
        let length = slope.length();
        if row.index > self.last.index + 2
            || length > WALL_SLOPE
            || !length.is_finite()
            || (row.along - self.along).abs() * chart.pitch.0 * chart.columns as f64 * 0.5 > 2.0 * tolerance
            || (dn - slope.1 * dv).abs() > tolerance
        {
            return false;
        }

        self.count += 1.0;
        self.covered += row.covered;
        self.last = row;
        self.height += dv / self.count;
        self.depth += dn / self.count;
        self.along += (row.along - self.along) / self.count;
        self.variance += (row.variance - self.variance) / self.count;
        self.height_scatter += dv * (row.height - self.height);
        self.height_depth += dv * (row.depth - self.depth);
        true
    }

    fn surface(&self, mid_u: f64) -> Surface {
        Surface {
            centre: P2(mid_u, self.height),
            offset: self.depth,
            slope: P2(self.along, self.rise().unwrap_or(0.0)),
            variance: self.variance,
        }
    }
}

#[derive(Clone, Copy)]
struct Band {
    first: usize,
    last: usize,
    covered: usize,
    first_covered: usize,
    last_covered: usize,
    plane: Surface,
}

impl Band {
    fn is_single_row(&self) -> bool {
        self.first == self.last
    }

    fn area(&self, chart: &Orientation, evidence: &[Evidence], below: Option<f64>, above: Option<f64>) -> f64 {
        let pitch = chart.pitch;
        let seam_area = |delta: f64, inside: usize, outside: Option<usize>| {
            let covered = if delta <= 0.0 {
                inside
            } else {
                // Extend at most into the adjoining mixed row. Its depth
                // range must reach this face for that column to contribute.
                outside.map_or(0, |row| {
                    let samples = &evidence[row * chart.columns..(row + 1) * chart.columns];
                    let tolerance = (3.0 * self.plane.variance.sqrt()).max(4.0);
                    samples
                        .iter()
                        .filter(|e| {
                            let depth = self.plane.depth_at(e.chart());
                            e.count > 0 && e.min_depth <= depth + tolerance && e.min_depth + e.depth_span >= depth - tolerance
                        })
                        .count()
                        .min(inside)
                })
            };
            delta.clamp(-pitch.1, pitch.1) * covered as f64
        };
        let begin = self.first as f64 * pitch.1;
        let end = (self.last + 1) as f64 * pitch.1;
        let below = below.map_or(0.0, |seam| seam_area(begin - seam, self.first_covered, self.first.checked_sub(1)));
        let past_last = self.last + 1;
        let above = above.map_or(0.0, |seam| seam_area(seam - end, self.last_covered, (past_last < chart.rows).then_some(past_last)));
        (self.covered as f64 * pitch.1 + below + above) * pitch.0
    }
}

/// Check that a cell's mean can be explained by the two faces and a planar chamfer.
fn follows_chamfer(e: &Evidence, pitch: P2, before: Surface, after: Surface, chamfer: Surface) -> bool {
    if e.count == 0 {
        return true;
    }
    let samples = (0..16).filter(|&i| e.chart_occupancy & (1 << i) != 0).map(|i| P2((i % 4) as f64 * 0.25, (i / 4) as f64 * 0.25));
    let count = f64::from(e.chart_occupancy.count_ones());
    let mean = samples.clone().fold(P2(0.0, 0.0), |sum, at| sum + at) * (1.0 / count);
    let predicted = samples
        .map(|at| {
            let at = e.chart() + P2((at.0 - mean.0) * pitch.0, (at.1 - mean.1) * pitch.1);
            let (a, b) = (before.depth_at(at), after.depth_at(at));
            chamfer.depth_at(at).clamp(a.min(b), a.max(b))
        })
        .sum::<f64>()
        / count;
    let variance = before.variance.max(after.variance).max(chamfer.variance);
    let noise = (3.0 * (variance / f64::from(e.count)).sqrt()).max(4.0);
    let footprint_error = 0.0625 * pitch.1 * chamfer.slope.1.abs();
    (e.depth() - predicted).abs() <= noise + footprint_error
}

fn chamfer_limits(at: P2, before: &Band, after: &Band, chamfer: Surface, pitch: f64) -> Option<(f64, f64)> {
    let a = chamfer.slope - before.plane.slope;
    let b = chamfer.slope - after.plane.slope;
    if chamfer.slope.1.abs() <= WALL_SLOPE || a.0.abs() > 0.5 * a.1.abs() || b.0.abs() > 0.5 * b.1.abs() {
        return None;
    }
    let start = at.1 + (before.plane.depth_at(at) - chamfer.depth_at(at)) / a.1;
    let end = at.1 + (after.plane.depth_at(at) - chamfer.depth_at(at)) / b.1;
    (start < end && start >= pitch * before.last as f64 && end <= pitch * (after.first + 1) as f64).then_some((start, end))
}

fn square_limit(pitch: P2, e: &Evidence, crossing: Option<Crossing>, before: Surface, after: Surface, middle: f64) -> Option<f64> {
    if e.count == 0 {
        return Some(middle);
    }
    let (a, b) = (before.depth_at(e.chart()), after.depth_at(e.chart()));
    let gap = (b - a).abs();
    let margin = 0.25 * gap;
    let (low, high) = (a.min(b), a.max(b));
    let spans_faces = e.min_depth <= low + margin && e.min_depth + e.depth_span >= high - margin;

    // When only the faces were scanned, use the separate vertical centroids
    // of their depth populations. Each face can have a different density.
    let band = (0.2 * pitch.0.min(pitch.1)).clamp(5.0, 15.0);
    let lower = ((low + margin) / band).ceil() as i64;
    let upper = ((high - margin) / band).floor() as i64;
    let empty_between = lower < upper && (lower..upper.min(lower.saturating_add(64))).all(|bin| e.depth_bands & (1 << (bin & 63)) == 0);
    if spans_faces && empty_between {
        let fraction = (e.depth() - a) / (b - a);
        if (0.02..=0.98).contains(&fraction) {
            let covariance = e.cross[2] - before.slope.0 * e.cross[0] - before.slope.1 * e.squares[1];
            let separation = covariance / ((b - a) * f64::from(e.count) * fraction * (1.0 - fraction));
            if separation > 0.0 && separation <= pitch.1 {
                let below = e.chart().1 - fraction * separation;
                let above = below + separation;
                return Some((below + above - middle).clamp(below, above).clamp(middle - 0.5 * pitch.1, middle + 0.5 * pitch.1));
            }
        }
        return Some(middle);
    }

    if matches!(crossing, Some(Crossing::Oblique(_) | Crossing::NoisyOblique(_))) {
        return None;
    }
    let variance = e.residual_variance(e.measured_slope());
    // Short square risers can carry relief below the crossing detector's
    // 100 mm threshold. Look for an observed depth range spanning both faces
    // and variation too large for a single sloped surface through the cell.
    let vertical = matches!(crossing, Some(Crossing::Perpendicular))
        || spans_faces && variance > (0.18 * gap).powi(2).max(4.0 * before.variance.max(after.variance));
    if vertical {
        return Some(e.chart().1);
    }
    ((e.depth() - a).abs() <= margin || (e.depth() - b).abs() <= margin).then_some(middle)
}

/// Verify that the apparent height change is a step across the wall, using
/// a bounded number of independent longitudinal stations.
fn seam(
    chart: &Orientation,
    evidence: &[Evidence],
    detected: &[Option<Crossing>],
    before: &Band,
    after: &Band,
    scratch: &mut Vec<f64>,
) -> Option<(f64, f64)> {
    let pitch = chart.pitch;
    let width = pitch.0 * chart.columns as f64;
    let v = pitch.1 * (before.last + after.first + 1) as f64 * 0.5;
    let gap = |u| after.plane.depth_at(P2(u, v)) - before.plane.depth_at(P2(u, v));
    let depth = gap(0.5 * width);
    let same_step = |other: f64| other * depth.signum() >= MIN_STEP;
    if !same_step(gap(0.0)) || !same_step(gap(width)) {
        return None;
    }
    // A broad unobserved region cannot establish an adjacent step. A chamfer
    // can span several rows, in proportion to its measured relief.
    if (after.first - before.last) as f64 * pitch.1 > depth.abs() / WALL_SLOPE + 2.0 * pitch.1 {
        return None;
    }
    // Test the seam inside any crossing already detected at a chart end on
    // its adjoining faces, where an end wall could mask the riser.
    let end_crosses =
        |col: usize| detected[before.last * chart.columns + col].is_some() || detected[after.first * chart.columns + col].is_some();
    let start = usize::from(end_crosses(0));
    let end = chart.columns - usize::from(end_crosses(chart.columns - 1));
    let span = end - start;
    let stations = span.min(SEAM_STATIONS);
    let mut squares = [0.0; SEAM_STATIONS];
    let mut square_count = 0;
    let mut chamfers = [(0.0, 0.0); SEAM_STATIONS];
    let mut count = 0;
    for station in 0..stations {
        let col = start + (2 * station + 1) * span / (2 * stations);
        let u = (col as f64 + 0.5) * pitch.0;
        let cell = |row: usize| row * chart.columns + col;
        let middle = (before.last + after.first) / 2;
        let rows = [middle, middle.saturating_sub(1).max(before.last), (middle + 1).min(after.first), before.last, after.first];
        let limits = rows.into_iter().find_map(|row| {
            let i = cell(row);
            let (Some(Crossing::Oblique(slope) | Crossing::NoisyOblique(slope)), e) = (detected[i], &evidence[i]) else { return None };
            let chamfer = Surface::new(e, slope);
            let limits = chamfer_limits(P2(u, v), before, after, chamfer, pitch.1)?;
            (before.last..=after.first)
                .all(|r| follows_chamfer(&evidence[cell(r)], pitch, before.plane, after.plane, chamfer))
                .then_some(limits)
        });
        if let Some(limits) = limits {
            chamfers[count] = limits;
            count += 1;
        }
        let square = match after.first - before.last {
            1 => Some(v),
            2 => {
                let row = before.last + 1;
                let i = cell(row);
                square_limit(pitch, &evidence[i], detected[i], before.plane, after.plane, v)
            }
            _ => None,
        };
        if let Some(height) = square {
            squares[square_count] = height;
            square_count += 1;
        }
    }
    if count * 3 >= 2 * stations {
        let start = median(scratch, chamfers[..count].iter().map(|limit| limit.0))?;
        let end = median(scratch, chamfers[..count].iter().map(|limit| limit.1))?;
        Some((start, end))
    } else if square_count * 3 >= 2 * stations {
        let height = median(scratch, squares[..square_count].iter().copied())?;
        Some((height, height))
    } else {
        None
    }
}

/// Select the largest individual full-length band by measured chart area.
pub(super) fn select(
    chart: &Orientation,
    evidence: &[Evidence],
    detected: &[Option<Crossing>],
    planes: &mut [Option<Surface>],
) -> Option<Surface> {
    if chart.columns < 4 || chart.rows < 2 * MIN_BAND_ROWS {
        return None;
    }
    let mid_u = 0.5 * chart.pitch.0 * chart.columns as f64;
    let mut scratch = Vec::new();
    let mut samples = Vec::new();
    let mut bands = Vec::new();
    let mut fit: Option<BandFit> = None;
    let mut finish = |fit: BandFit| {
        if fit.rise().is_some() {
            bands.push(Band {
                first: fit.first.index,
                last: fit.last.index,
                covered: fit.covered,
                first_covered: fit.first.covered,
                last_covered: fit.last.covered,
                plane: fit.surface(mid_u),
            });
        }
    };
    for (row, (evidence, detected)) in evidence.chunks(chart.columns).zip(detected.chunks(chart.columns)).enumerate() {
        let Some(profile) = profile(chart, row, evidence, detected, &mut scratch, &mut samples) else { continue };
        if let Some(mut band) = fit {
            if band.extend(profile, chart) {
                fit = Some(band);
                continue;
            }
            finish(band);
        }
        fit = Some(BandFit::new(profile));
    }
    if let Some(fit) = fit {
        finish(fit);
    }

    // A single resolved face row can separate two courses at different
    // levels. A rough or sloped row on a riser cannot establish another face.
    let bands: Vec<_> = bands
        .iter()
        .enumerate()
        .filter_map(|(i, band)| {
            if !band.is_single_row() {
                return Some(*band);
            }
            let before = i.checked_sub(1).and_then(|i| bands.get(i))?;
            let after = bands.get(i + 1)?;
            let follows = |neighbor: &Band| {
                let noise = (3.0 * (band.plane.variance + neighbor.plane.variance).sqrt()).max(4.0);
                !neighbor.is_single_row()
                    && band.plane.variance <= (2.0 * neighbor.plane.variance).max(4.0)
                    && (band.plane.slope - neighbor.plane.slope).length() * chart.pitch.1 <= noise
            };
            (follows(before) && follows(after)).then_some(*band)
        })
        .collect();
    let joins: Vec<_> = bands.windows(2).map(|pair| seam(chart, evidence, detected, &pair[0], &pair[1], &mut scratch)).collect();
    // A coherent course can be measured even where individual bins lack
    // enough returns to fit a local plane. Only attach observations that
    // agree with that course, leaving unrelated curved work intact.
    for (i, band) in bands.iter().enumerate() {
        if i.checked_sub(1).and_then(|i| joins[i]).is_none() && joins.get(i).copied().flatten().is_none() {
            continue;
        }
        let tolerance = (5.0 * band.plane.variance.sqrt()).max(12.0);
        for j in band.first * chart.columns..(band.last + 1) * chart.columns {
            let e = &evidence[j];
            if e.count != 0
                && detected[j].is_none()
                && (e.depth() - band.plane.depth_at(e.chart())).abs() <= tolerance
                && e.residual_variance(band.plane.slope) <= tolerance.powi(2)
            {
                planes[j] = Some(band.plane);
            }
        }
    }
    let candidates = || {
        bands.iter().enumerate().filter_map(|(i, band)| {
            let below = i.checked_sub(1).and_then(|i| joins[i]);
            let above = joins.get(i).copied().flatten();
            if band.is_single_row() || (below.is_none() && above.is_none()) {
                return None;
            }
            let area = band.area(chart, evidence, below.map(|(_, end)| end), above.map(|(start, _)| start));
            Some((area, band.plane))
        })
    };
    let largest = candidates().map(|(area, _)| area).max_by(f64::total_cmp)?;
    let centre = P2(mid_u, 0.5 * chart.pitch.1 * chart.rows as f64);
    let half_row_area = mid_u * chart.pitch.1;
    candidates()
        // Account for the location of a seam within a measured chart row.
        .filter(|(area, _)| largest - area <= half_row_area)
        .min_by(|(_, a), (_, b)| a.depth_at(centre).abs().total_cmp(&b.depth_at(centre).abs()))
        .map(|(_, plane)| plane)
}
