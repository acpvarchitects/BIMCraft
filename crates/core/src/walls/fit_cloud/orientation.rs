//! Separate surfaces running across a wall's chart from the wall's own returns.

use crate::geom::P2;

/// Each interval of the control grid has this many observation bins in each chart direction.
const SUBDIVISIONS: usize = 8;
/// A wider search lets a thick intersection use wall returns beyond its neighboring bins.
const SUPPORT_RADII: [usize; 3] = [1, 2, 4];
/// Tenth-millimetre evidence coordinates leave the fitted measurements themselves unchanged.
const EVIDENCE_SCALE: f64 = 10.0;

#[derive(Default)]
struct Accumulator {
    count: u32,
    sums: [i64; 3],
    products: [i128; 6],
    depth_bands: u64,
}

impl Accumulator {
    fn observe(&mut self, P2(u, v): P2, offset: f64, band_width: f64) {
        // The fit charts are bounded by model coordinates and the scan holds at most five
        // million points. At 10 ticks/mm the coordinate sums are below 3e17 and even
        // products of two sums fit i128. Integer moments do not depend on scan order.
        let coords = [u, v, offset].map(|x| (x * EVIDENCE_SCALE).round() as i64);
        for (sum, coord) in self.sums.iter_mut().zip(coords) {
            *sum += coord;
        }
        let [u, v, n] = coords.map(i128::from);
        for (sum, product) in self.products.iter_mut().zip([u * u, v * v, n * n, u * v, u * n, v * n]) {
            *sum += product;
        }
        self.count += 1;

        // Hash physical distance bands into a fixed sketch. Collisions only reduce
        // the evidence for a sheet and cannot turn a few outliers into one.
        let band = (offset / band_width).floor() as i64;
        self.depth_bands |= 1 << (band & 63);
    }

    fn finish(self) -> Evidence {
        let count = self.count.max(1);
        let scale = 1.0 / (f64::from(count) * EVIDENCE_SCALE * EVIDENCE_SCALE);
        let [u, v, n] = self.sums.map(i128::from);
        let [uu, vv, nn, uv, un, vn] = std::array::from_fn(|i| {
            let product = [u * u, v * v, n * n, u * v, u * n, v * n][i];
            (self.products[i] * i128::from(count) - product) as f64 * scale
        });
        Evidence {
            count: self.count,
            mean: self.sums.map(|sum| sum as f64 / (f64::from(count) * EVIDENCE_SCALE)),
            squares: [uu, vv, nn],
            cross: [uv, un, vn],
            depth_bands: self.depth_bands,
        }
    }
}

struct Evidence {
    count: u32,
    mean: [f64; 3],
    squares: [f64; 3],
    cross: [f64; 3],
    depth_bands: u64,
}

impl Evidence {
    fn scatters(&self) -> [f64; 2] {
        let [u, v, _] = self.squares;
        let trace = u + v;
        let separation = (u - v).hypot(2.0 * self.cross[0]);
        [0.5 * (trace - separation).max(0.0), 0.5 * (trace + separation)]
    }

    fn spans_depth(&self) -> bool {
        if self.count < 8 || self.depth_bands.count_ones() < 4 {
            return false;
        }
        let [narrow, broad] = self.scatters();
        // A perpendicular sheet has more spread along the nominal normal than
        // across its narrow chart axis. Discount spread that follows the broad
        // chart axis, as it does along a scan line on an inclined wall surface.
        let [u, v, normal] = self.squares;
        let [uv, un, vn] = self.cross;
        let along = if u >= v { P2(broad - v, uv) } else { P2(uv, broad - u) }.unit();
        let explained = P2(un, vn).dot(along).powi(2) / broad.max(f64::MIN_POSITIVE);
        normal - explained > 4.0 * narrow + 64.0 * f64::from(self.count)
    }

    fn points_across_wall(&self) -> bool {
        self.spans_depth() && self.scatters()[1] > 4.0 * f64::from(self.count)
    }

    fn chart(&self) -> P2 {
        P2(self.mean[0], self.mean[1])
    }

    fn depth(&self) -> f64 {
        self.mean[2]
    }

    fn residual_variance(&self, slope: P2) -> f64 {
        let [uv, un, vn] = self.cross;
        let [u, v, n] = self.squares;
        (n + slope.0 * (slope.0 * u + 2.0 * (slope.1 * uv - un)) + slope.1 * (slope.1 * v - 2.0 * vn)).max(0.0) / f64::from(self.count)
    }
}

enum Filter {
    Keep,
    Across,
    Near { centre: P2, offset: f64, slope: P2, tolerance: f64 },
}

impl Filter {
    /// Estimate the wall crossing a bin using wall-like bins on its perimeter.
    fn supported(centre: P2, pitch: P2, neighbors: &[&Evidence]) -> Self {
        let weight = |e: &Evidence| {
            let d = e.chart() - centre;
            1.0 / (1.0 + (d.0 / pitch.0).powi(2) + (d.1 / pitch.1).powi(2))
        };
        let mut total = 0.0;
        let mut chart = P2(0.0, 0.0);
        let mut normal = 0.0;
        for &e in neighbors {
            let w = weight(e);
            total += w;
            chart = chart + e.chart() * w;
            normal += e.depth() * w;
        }
        if total == 0.0 {
            return Self::Across;
        }
        let mean = chart * (1.0 / total);
        let offset = normal / total;
        let (mut uu, mut vv, mut uv, mut un, mut vn) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for &e in neighbors {
            let w = weight(e);
            let P2(u, v) = e.chart() - mean;
            let n = e.depth() - offset;
            // Centroids in one row almost lie on a line, even when the returns
            // cover both chart directions. Include the within-bin spread in the
            // fit, with the same total weight for each bin as for its centroid.
            let each = w / f64::from(e.count);
            let [u2, v2, _] = e.squares;
            let [u_v, u_n, v_n] = e.cross;
            uu += u * u * w + each * u2;
            vv += v * v * w + each * v2;
            uv += u * v * w + each * u_v;
            un += u * n * w + each * u_n;
            vn += v * n * w + each * v_n;
        }
        // Limit the effect of a weakly constrained slope when support is on only
        // one side of the bin, for example along a jamb or beside an unobserved patch.
        let ridge = 0.001 * (uu + vv).max(1.0);
        (uu, vv) = (uu + ridge, vv + ridge);
        let det = uu * vv - uv * uv;
        let slope = P2((un * vv - vn * uv) / det, (vn * uu - un * uv) / det);
        let sum_error = neighbors.iter().fold(0.0, |sum, &e| {
            let away = e.depth() - offset - slope.dot(e.chart() - mean);
            sum + weight(e) * (away * away + e.residual_variance(slope))
        });
        let tolerance = (3.0 * (sum_error / total).sqrt()).max(4.0);
        Self::Near { centre: mean, offset, slope, tolerance }
    }

    fn accepts(&self, at: P2, measured: f64) -> bool {
        match *self {
            Self::Keep => true,
            Self::Across => false,
            Self::Near { centre, offset, slope, tolerance } => (measured - offset - slope.dot(at - centre)).abs() <= tolerance,
        }
    }
}

pub(super) struct Orientation {
    columns: usize,
    rows: usize,
    pitch: P2,
    filters: Vec<Filter>,
}

impl Orientation {
    fn cell(&self, P2(u, v): P2) -> (usize, usize) {
        let (u, v) = ((u / self.pitch.0) as usize, (v / self.pitch.1) as usize);
        (u.min(self.columns - 1), v.min(self.rows - 1))
    }

    pub(super) fn measure(size: P2, intervals: [usize; 2], points: impl Iterator<Item = (P2, f64)>) -> Self {
        let [columns, rows] = intervals.map(|n| n.max(1) * SUBDIVISIONS);
        let pitch = P2(size.0 / columns as f64, size.1 / rows as f64);
        let mut orientation = Self { columns, rows, pitch, filters: Vec::new() };
        let mut accumulators: Vec<_> = (0..columns * rows).map(|_| Accumulator::default()).collect();
        let band_width = (0.2 * pitch.0.min(pitch.1)).clamp(5.0, 15.0);
        for (at, offset) in points {
            let (u, v) = orientation.cell(at);
            accumulators[v * columns + u].observe(at, offset, band_width);
        }

        let evidence: Vec<_> = accumulators.into_iter().map(Accumulator::finish).collect();
        let anchors: Vec<_> = evidence.iter().map(|e| e.count > 0 && !e.spans_depth()).collect();
        let mut neighbors = Vec::new();
        orientation.filters = evidence
            .iter()
            .enumerate()
            .map(|(index, e)| {
                if !e.points_across_wall() {
                    return Filter::Keep;
                }
                let (u, v) = (index % columns, index / columns);
                let centre = P2((u as f64 + 0.5) * pitch.0, (v as f64 + 0.5) * pitch.1);
                for radius in SUPPORT_RADII {
                    neighbors.clear();
                    for row in v.saturating_sub(radius)..=(v + radius).min(rows - 1) {
                        for col in u.saturating_sub(radius)..=(u + radius).min(columns - 1) {
                            let index = row * columns + col;
                            if anchors[index] {
                                neighbors.push(&evidence[index]);
                            }
                        }
                    }
                    if neighbors.len() >= 3 {
                        break;
                    }
                }
                Filter::supported(centre, pitch, &neighbors)
            })
            .collect();
        orientation
    }

    pub(super) fn accepts(&self, at: P2, offset: f64) -> bool {
        let (u, v) = self.cell(at);
        self.filters[v * self.columns + u].accepts(at, offset)
    }
}
