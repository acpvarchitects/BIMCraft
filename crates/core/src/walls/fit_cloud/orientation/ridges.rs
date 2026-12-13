use super::{
    Crossing, EVIDENCE_SCALE, Evidence, MAX_WALL_RELIEF, MIN_DENSE_RETURNS, MIN_WALL_ANCHOR_RETURNS, Orientation, P2, Surface, WALL_SLOPE,
};

#[derive(Clone, Copy)]
struct Sample {
    along: f64,
    across: f64,
    rise: f64,
    count: f64,
}

struct Line {
    offset: f64,
    slope: f64,
    centre: f64,
    scatter: f64,
    count: f64,
}

impl Line {
    fn fit(samples: impl Iterator<Item = Sample>, min_span: f64) -> Option<Self> {
        let (mut n, mut x, mut y, mut xx, mut xy) = (0.0, 0.0, 0.0, 0.0, 0.0);
        let (mut near, mut far) = (f64::INFINITY, f64::NEG_INFINITY);
        for Sample { along, rise, count, .. } in samples {
            n += count;
            x += count * along;
            y += count * rise;
            xx += count * along * along;
            xy += count * along * rise;
            near = near.min(along);
            far = far.max(along);
        }
        if far - near < min_span {
            return None;
        }
        let centre = x / n;
        let scatter = xx - x * centre;
        let slope = (xy - y * centre) / scatter;
        Some(Self { offset: y / n - slope * centre, slope, centre, scatter, count: n })
    }

    fn at(&self, x: f64) -> f64 {
        self.offset + self.slope * x
    }

    fn leverage(&self, x: f64) -> f64 {
        self.count.recip() + (x - self.centre).powi(2) / self.scatter
    }
}

struct Ridge {
    rising: Line,
    falling: Line,
    peak: f64,
    toes: [f64; 2],
}

fn covered(o: &Orientation, e: &Evidence) -> bool {
    e.count >= MIN_DENSE_RETURNS && o.covered_cell(e)
}

impl Ridge {
    fn measure(samples: &[Sample], pitch: f64, stripe: f64, noise: f64) -> Option<Self> {
        let primary = || samples.iter().copied().filter(|s| s.across.abs() <= 0.25 * stripe);
        let high = primary().filter(|s| (-0.5 * pitch..=1.5 * pitch).contains(&s.along)).max_by(|a, b| a.rise.total_cmp(&b.rise))?;
        if high.rise <= 4.0 * noise || high.rise > MAX_WALL_RELIEF + noise {
            return None;
        }
        // The middle of each flank avoids the strips where a toe or the crest
        // can share samples from both of the planes that meet there.
        let flank = || primary().filter(|s| (0.15 * high.rise..=0.85 * high.rise).contains(&s.rise));
        let rising = Line::fit(flank().filter(|s| s.along < high.along), 0.125 * pitch)?;
        let falling = Line::fit(flank().filter(|s| s.along > high.along), 0.125 * pitch)?;
        if rising.slope <= WALL_SLOPE || falling.slope >= -WALL_SLOPE {
            return None;
        }
        let peak = (falling.offset - rising.offset) / (rising.slope - falling.slope);
        let height = rising.at(peak);
        if (peak - high.along).abs() > 0.25 * pitch || height < high.rise - noise {
            return None;
        }
        let toes = [-rising.offset / rising.slope, -falling.offset / falling.slope];
        Some(Self { rising, falling, peak, toes })
    }

    fn rise(&self, along: f64) -> f64 {
        self.rising.at(along).min(self.falling.at(along)).max(0.0)
    }

    fn deep(&self, base: &Line, variance: f64) -> bool {
        let gradient = self.rising.slope - self.falling.slope;
        // The intersection weights each flank's depth uncertainty by the
        // opposite flank's slope. The surrounding wall adds its own error.
        let leverage = base.leverage(self.peak)
            + (self.falling.slope / gradient).powi(2) * self.rising.leverage(self.peak)
            + (self.rising.slope / gradient).powi(2) * self.falling.leverage(self.peak);
        let height = self.rise(self.peak) - 3.0 * (variance * leverage).sqrt();
        (height * EVIDENCE_SCALE).round() > MAX_WALL_RELIEF * EVIDENCE_SCALE
    }

    fn agrees(&self, sample: Sample, half_subcell: f64, noise: f64) -> bool {
        let Sample { along, rise, .. } = sample;
        // Within a subcell containing a join, the mean of the returns can
        // differ from the depth evaluated at their mean chart position.
        let margin = [self.toes[0], self.peak, self.toes[1]]
            .into_iter()
            .map(|join| (half_subcell - (along - join).abs()).max(0.0))
            .fold(0.0, f64::max)
            * self.rising.slope.max(-self.falling.slope);
        (rise - self.rise(along)).abs() <= noise + margin
    }

    fn confirmed(&self, samples: &[Sample], pitch: f64, stripe: f64, half_subcell: f64, noise: f64) -> bool {
        // Confirm the same shape above and below the fitting transect. Each
        // side must separately sample both flanks and both wall attachments.
        let mut spans = [[(f64::INFINITY, f64::NEG_INFINITY); 4]; 2];
        for &sample in samples {
            let Sample { along, across, .. } = sample;
            if across.abs() > 0.75 * stripe || along < self.toes[0] - pitch || along > self.toes[1] + pitch {
                continue;
            }
            if !self.agrees(sample, half_subcell, noise) {
                return false;
            }
            if across.abs() <= 0.25 * stripe {
                continue;
            }
            let region = [self.toes[0], self.peak, self.toes[1]].partition_point(|&join| join < along);
            let (lo, hi) = &mut spans[usize::from(across > 0.0)][region];
            *lo = lo.min(along);
            *hi = hi.max(along);
        }
        spans.iter().flatten().all(|&(lo, hi)| hi - lo >= 0.125 * pitch)
    }

    fn cell_error(&self, chart: &Orientation, i: usize, coordinates: impl Fn(P2) -> f64, error: impl Fn(P2) -> f64) -> f64 {
        let lo = P2((i % chart.columns) as f64 * chart.pitch.0, (i / chart.columns) as f64 * chart.pitch.1);
        let (du, dv) = (P2(chart.pitch.0, 0.0), P2(0.0, chart.pitch.1));
        let edges = [(lo, du), (lo + dv, du), (lo, dv), (lo + du, dv)];
        let mut largest: f64 = 0.0;
        // The deviation between the cell plane and the measured ridge is linear
        // on either side of a join. Its extremes occur at corners and at joins
        // where they cross the cell boundary.
        for (start, edge) in edges {
            let at_start = coordinates(start);
            let at_end = coordinates(start + edge);
            largest = largest.max(error(start)).max(error(start + edge));
            for join in [self.toes[0], self.peak, self.toes[1]] {
                let fraction = (join - at_start) / (at_end - at_start);
                if 0.0 < fraction && fraction < 1.0 {
                    largest = largest.max(error(start + edge * fraction));
                }
            }
        }
        largest
    }
}

fn wall_anchor(o: &Orientation, i: usize, seed: Surface, evidence: &[Evidence], detected: &[Option<Crossing>]) -> Option<Surface> {
    let up = seed.slope.unit();
    let across = P2(-up.1, up.0);
    let pitch = (up.0 * o.pitch.0).hypot(up.1 * o.pitch.1);
    let stripe = (across.0 * o.pitch.0).hypot(across.1 * o.pitch.1);
    o.nearby(i, 4)
        .filter_map(|j| {
            let e = &evidence[j];
            let d = e.chart() - seed.centre;
            if detected[j].is_some() || d.dot(up) > -pitch || d.dot(across).abs() > 0.75 * stripe || !covered(o, e) {
                return None;
            }
            let slope = e.measured_slope();
            let wall = Surface::new(e, slope);
            let tol = (3.0 * wall.variance.sqrt()).max(4.0);
            (slope.length() <= WALL_SLOPE
                && seed.offset > wall.depth_at(seed.centre) + tol
                && seed.depth_at(wall.centre) < wall.offset + tol)
                .then_some(wall)
        })
        .min_by(|a, b| a.variance.total_cmp(&b.variance))
}

pub(super) fn restore(
    o: &Orientation,
    evidence: &[Evidence],
    detected: &[Option<Crossing>],
    buffer: &mut [bool],
    surfaces: &mut [Option<Surface>],
    projecting: &mut [bool],
) {
    let mut samples = Vec::new();
    let mut restored = vec![false; evidence.len()];
    for (i, detection) in detected.iter().enumerate() {
        let Some(Crossing::Oblique(slope) | Crossing::NoisyOblique(slope)) = *detection else { continue };
        if restored[i] || !covered(o, &evidence[i]) {
            continue;
        }
        let seed = Surface::new(&evidence[i], slope);
        let Some(wall) = wall_anchor(o, i, seed, evidence, detected) else { continue };
        let axis = (seed.slope - wall.slope).unit();
        let normal = P2(-axis.1, axis.0);
        let pitch = (axis.0 * o.pitch.0).hypot(axis.1 * o.pitch.1);
        let stripe = (normal.0 * o.pitch.0).hypot(normal.1 * o.pitch.1);
        let half_subcell = 0.125 * (axis.0.abs() * o.pitch.0 + axis.1.abs() * o.pitch.1);
        let noise = (3.0 * wall.variance.sqrt()).max(4.0);
        let sample = |at: P2, depth: f64, count: u32| {
            let shift = at - seed.centre;
            Sample { along: shift.dot(axis), across: shift.dot(normal), rise: depth - wall.depth_at(at), count: f64::from(count) }
        };
        samples.clear();
        for j in o.nearby(i, 4) {
            if (evidence[j].chart() - seed.centre).dot(normal).abs() > 1.5 * stripe || !covered(o, &evidence[j]) {
                continue;
            }
            let measured = evidence[j].subcell_means().filter(|&(_, _, count)| count >= MIN_WALL_ANCHOR_RETURNS);
            samples.extend(measured.map(|(at, depth, count)| sample(at, depth, count)).filter(|s| s.across.abs() <= 0.75 * stripe));
        }
        let Some(ridge) = Ridge::measure(&samples, pitch, stripe, noise) else { continue };
        if !ridge.confirmed(&samples, pitch, stripe, half_subcell, noise) {
            continue;
        }
        // Re-anchor the transect on both observed wall shoulders. A small slope
        // error in the starting wall bin can bias an extrapolated 100 mm crest.
        let outside = |s: &Sample| {
            let [lo, hi] = ridge.toes;
            (lo - pitch..lo - half_subcell).contains(&s.along) || (hi + half_subcell..hi + pitch).contains(&s.along)
        };
        let Some(base) = Line::fit(samples.iter().copied().filter(outside), pitch) else { continue };
        for s in &mut samples {
            s.rise -= base.at(s.along);
        }
        let Some(ridge) = Ridge::measure(&samples, pitch, stripe, noise) else { continue };
        if !ridge.confirmed(&samples, pitch, stripe, half_subcell, noise) {
            continue;
        }
        let deep = ridge.deep(&base, wall.variance);
        let sample = |at, depth, count| {
            let mut s = sample(at, depth, count);
            s.rise -= base.at(s.along);
            s
        };
        let band_width = (0.2 * o.pitch.0.min(o.pitch.1)).clamp(5.0, 15.0);
        for j in o.nearby(i, 3) {
            let e = &evidence[j];
            if restored[j] || !covered(o, e) || e.separated_depths(band_width) {
                continue;
            }
            let at = sample(e.chart(), e.depth(), e.count);
            // Apply the corroborated model to the neighboring transect too.
            // At the chart edge a crest cell can only be observed from one side.
            if at.across.abs() > 1.25 * stripe || at.along < ridge.toes[0] - 0.5 * pitch || at.along > ridge.toes[1] + 0.5 * pitch {
                continue;
            }
            let [peak, u, v] = e.peak;
            let at_peak = sample(P2(u, v), peak, 1);
            if (at_peak.rise - ridge.rise(at_peak.along)).abs() > 1.5 * noise
                || !e.subcell_means().all(|(at, depth, count)| ridge.agrees(sample(at, depth, count), half_subcell, noise))
            {
                continue;
            }
            if deep {
                if ridge.rise(at_peak.along) > noise {
                    surfaces[j] = None;
                    projecting[j] = true;
                    buffer[j] = true;
                    restored[j] = true;
                }
                continue;
            }
            let mut surface = Surface::new(e, e.measured_slope());
            let along = |at: P2| (at - seed.centre).dot(axis);
            let error = ridge.cell_error(o, j, along, |at| {
                let expected = wall.depth_at(at) + base.at(along(at)) + ridge.rise(along(at));
                (surface.depth_at(at) - expected).abs()
            });
            surface.variance = surface.variance.max(((error + noise) / 3.0).powi(2));
            surfaces[j] = Some(surface);
            buffer[j] = false;
            projecting[j] = false;
            restored[j] = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sharp_ridge_relief_is_stable_across_evidence_grid_offsets() {
        let size = P2(1125.0, 500.0);
        for (height, angle, noise) in
            [(60.0, 0.0_f64, 0.5), (80.0, 0.0, 1.5), (100.0, 0.0, 1.5), (80.0, 30.0, 1.5), (102.0, 0.0, 0.5), (125.0, 0.0, 0.5)]
        {
            let (sin, cos) = angle.to_radians().sin_cos();
            for phase in 0..8 {
                let centre = P2(500.0 + height + 62.5 * f64::from(phase) / 8.0, 250.0);
                let points = (0..=1125).step_by(5).flat_map(|u: i32| {
                    (0..=500).step_by(5).map(move |v| {
                        let at = P2(f64::from(u), f64::from(v));
                        let rise = (height - (at - centre).dot(P2(cos, sin)).abs()).max(0.0);
                        let error = noise * f64::from((17 * u + 23 * v).rem_euclid(19) - 9) / 9.0;
                        (at, 60.0 + rise + error, rise)
                    })
                });
                let fit = Orientation::measure(size, points.clone().map(|(at, depth, _)| (at, depth)));
                let wall = points.clone().filter(|&(_, _, rise)| rise == 0.0);
                let wall_retained = wall.clone().filter(|&(at, depth, _)| fit.accepts(at, depth)).count();
                assert!(100 * wall_retained >= 99 * wall.count(), "height {height}, offset {phase}: lost wall returns around the ridge");
                let crest = points.filter(|&(at, _, rise)| (100.0..=400.0).contains(&at.1) && rise >= 0.8 * height);
                let retained = crest.clone().filter(|&(at, depth, _)| fit.accepts(at, depth)).count();
                let total = crest.count();
                if height <= MAX_WALL_RELIEF {
                    assert!(100 * retained >= 90 * total, "height {height}, offset {phase}: kept {retained}/{total} crest returns");
                } else {
                    assert_eq!(retained, 0, "height {height}, offset {phase}: kept crest returns");
                }
            }
        }
    }
}
