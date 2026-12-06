//! Separate surfaces running across a wall's chart from the wall's own returns.

use crate::geom::P2;

/// Survey evidence uses a physical chart scale, independent of the authored control grid.
const EVIDENCE_PITCH: f64 = 62.5;
/// Coarsen the pitch on very large walls before allocating the evidence grid.
const MAX_EVIDENCE_BINS: usize = 128_000;
/// A resolvable local plane with a steeper gradient is evidence of a crossing surface.
const WALL_SLOPE: f64 = 0.65;
/// Deeper projections are modeled separately from the main wall surface.
const MAX_WALL_RELIEF: f64 = 100.0;
/// Extrapolating the wall beside a crossing requires densely sampled evidence.
const MIN_DENSE_RETURNS: u32 = 25;
/// Several returns can support a wall anchor even beside much denser clutter.
const MIN_WALL_ANCHOR_RETURNS: u32 = 3;
/// A wall attachment must extend across the slope, beyond a clipped sliver.
const WALL_ATTACHMENT_SPREAD: f64 = 4.0;
/// A wider search lets a thick intersection use wall returns beyond its neighboring bins.
const SUPPORT_RADII: [usize; 3] = [1, 2, 4];
/// Search beyond the buffer around a dense oblique junction.
const DENSE_SUPPORT_RADII: [usize; 4] = [2, 4, 8, 16];
/// Tenth-millimetre evidence coordinates leave the fitted measurements themselves unchanged.
const EVIDENCE_SCALE: f64 = 10.0;

#[derive(Clone, Copy, Default)]
struct EdgeDepth {
    count: u32,
    sum: i64,
}

impl EdgeDepth {
    fn observe(&mut self, depth: i64) {
        self.count += 1;
        self.sum += depth;
    }

    fn mean(self) -> Option<f64> {
        (self.count >= MIN_WALL_ANCHOR_RETURNS).then(|| self.sum as f64 / (f64::from(self.count) * EVIDENCE_SCALE))
    }
}

#[derive(Default)]
struct Accumulator {
    count: u32,
    sums: [i64; 3],
    products: [i128; 6],
    depth_bands: u64,
    depth_bounds: [i64; 2],
    peak: [i64; 3],
    chart_occupancy: u16,
    edge_depths: [EdgeDepth; 4],
}

impl Accumulator {
    fn observe(&mut self, P2(u, v): P2, offset: f64, band_width: f64, subcell: usize) {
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
        let peak = [coords[2], coords[0], coords[1]];
        if self.count == 0 {
            self.depth_bounds = [coords[2]; 2];
            self.peak = peak;
        } else {
            self.peak = self.peak.max(peak);
        }
        self.depth_bounds[0] = self.depth_bounds[0].min(coords[2]);
        self.depth_bounds[1] = self.depth_bounds[1].max(coords[2]);
        self.count += 1;

        // Hash physical distance bands into a fixed sketch. Collisions only reduce
        // the evidence for a sheet and cannot turn a few outliers into one.
        let band = (offset / band_width).floor() as i64;
        self.depth_bands |= 1 << (band & 63);
        self.chart_occupancy |= 1 << subcell;
        let (col, row) = (subcell % 4, subcell / 4);
        for (edge, present) in [col == 0, col == 3, row == 0, row == 3].into_iter().enumerate() {
            if present {
                self.edge_depths[edge].observe(coords[2]);
            }
        }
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
            chart_occupancy: self.chart_occupancy,
            peak: self.peak.map(|coord| coord as f64 / EVIDENCE_SCALE),
            edge_depths: self.edge_depths,
            min_depth: self.depth_bounds[0] as f64 / EVIDENCE_SCALE,
            depth_span: (self.depth_bounds[1] - self.depth_bounds[0]) as f64 / EVIDENCE_SCALE,
        }
    }
}

struct Evidence {
    count: u32,
    mean: [f64; 3],
    squares: [f64; 3],
    cross: [f64; 3],
    depth_bands: u64,
    min_depth: f64,
    depth_span: f64,
    chart_occupancy: u16,
    peak: [f64; 3],
    edge_depths: [EdgeDepth; 4],
}

#[derive(Clone, Copy)]
enum Crossing {
    Perpendicular,
    Oblique(P2),
    NoisyOblique(P2),
}

impl Evidence {
    fn scatters(&self) -> [f64; 2] {
        let [u, v, _] = self.squares;
        let trace = u + v;
        let separation = (u - v).hypot(2.0 * self.cross[0]);
        [0.5 * (trace - separation).max(0.0), 0.5 * (trace + separation)]
    }

    fn crossing(&self) -> Option<Crossing> {
        if self.count < 5 || self.depth_bands.count_ones() < 3 {
            return None;
        }
        let count = f64::from(self.count);
        let [narrow, broad] = self.scatters();
        // A perpendicular sheet has more spread along the nominal normal than
        // across its narrow chart axis. Discount spread that follows the broad
        // chart axis, as it does along a scan line on an inclined wall surface.
        let [u, v, normal] = self.squares;
        let [uv, un, vn] = self.cross;
        let along = if u >= v { P2(broad - v, uv) } else { P2(uv, broad - u) }.unit();
        let explained = P2(un, vn).dot(along).powi(2) / broad.max(f64::MIN_POSITIVE);
        // A broad depth range is evidence of a crossing even in a mixed bin.
        // A thin noisy profile line alone does not establish a sheet.
        let perpendicular = self.depth_span >= 100.0 && normal - explained > narrow + 64.0 * count;

        // A splayed reveal can have a full chart footprint. The gradient of a
        // well-resolved plane separates it from ordinary wall slopes and noise.
        let det = u * v - uv * uv;
        if narrow >= count && det > 0.0 {
            let slope = P2((un * v - vn * uv) / det, (vn * u - un * uv) / det);
            let explained = slope.dot(P2(un, vn));
            let residual = (normal - explained).max(0.0);
            if slope.length() > WALL_SLOPE && residual < 0.12 * explained {
                return Some(Crossing::Oblique(slope));
            }
            if self.count >= MIN_DENSE_RETURNS
                && residual < 0.55 * explained
                && slope.length() > WALL_SLOPE + 3.0 * (residual / count / narrow).sqrt()
            {
                return Some(Crossing::NoisyOblique(slope));
            }
        }
        perpendicular.then_some(Crossing::Perpendicular)
    }

    fn connected_footprint(&self) -> bool {
        // Observations in opposite corners can have wide covariance despite
        // a gap in measured chart coverage. Check the occupied 4×4 subcells.
        let occupied = self.chart_occupancy;
        let mut reached = occupied & occupied.wrapping_neg();
        loop {
            let neighbors = ((reached & !0x8888) << 1) | ((reached & !0x1111) >> 1) | (reached << 4) | (reached >> 4);
            let expanded = reached | (neighbors & occupied);
            if expanded == reached {
                return reached == occupied;
            }
            reached = expanded;
        }
    }

    fn separated_depths(&self, band_width: f64) -> bool {
        // A gap between two groups of occupied depth bands can distinguish the
        // underlying masonry from a second face in the same chart cell. Only
        // inspect spans that fit in the cyclic 64-band sketch without wrapping.
        if self.count < MIN_DENSE_RETURNS || self.depth_span > 60.0 * band_width {
            return false;
        }
        let half_tick = 0.5 / EVIDENCE_SCALE;
        let first_band = ((self.min_depth - half_tick) / band_width).floor() as i64;
        let bands = self.depth_bands.rotate_right((first_band & 63) as u32);
        let mut lower = bands;
        while lower.count_ones() > 2 {
            lower &= lower - 1;
            let gap = lower.trailing_zeros();
            if gap > 0 && (bands >> (gap - 1)) & 1 == 0 && (bands & !lower).count_ones() >= 2 {
                return true;
            }
        }
        false
    }

    fn lateral_support(&self) -> bool {
        self.scatters()[1] > 4.0 * f64::from(self.count)
    }

    fn measured_slope(&self) -> P2 {
        let [u, v, _] = self.squares;
        let [uv, un, vn] = self.cross;
        let ridge = 0.001 * (u + v).max(1.0);
        let (u, v) = (u + ridge, v + ridge);
        let det = u * v - uv * uv;
        P2((un * v - vn * uv) / det, (vn * u - un * uv) / det)
    }

    fn wall_slope(&self) -> P2 {
        let slope = self.measured_slope();
        slope * (WALL_SLOPE / slope.length().max(WALL_SLOPE))
    }

    fn wall_roughness(&self) -> f64 {
        self.residual_variance(self.wall_slope()).sqrt()
    }

    fn spread_along(&self, P2(a, b): P2) -> f64 {
        let [u, v, _] = self.squares;
        let uv = self.cross[0];
        ((a * a * u + 2.0 * a * b * uv + b * b * v) / f64::from(self.count)).max(0.0).sqrt()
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
    Step(usize),
    Near { centre: P2, offset: f64, slope: P2, tolerance: f64 },
}

impl Filter {
    /// Estimate the wall crossing a bin using wall-like bins on its perimeter.
    fn supported(centre: P2, pitch: P2, neighbors: &[&Evidence]) -> Self {
        Self::fit(centre, pitch, neighbors, true)
    }

    fn fit(centre: P2, pitch: P2, neighbors: &[&Evidence], regularize: bool) -> Self {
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
        let spread = uu + vv;
        let resolved = uu * vv - uv * uv > 0.000001 * spread * spread;
        let ridge = if regularize || !resolved { 0.001 * spread.max(1.0) } else { 0.0 };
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

    fn accepts(&self, at: P2, measured: f64, steps: &[[Surface; 2]]) -> bool {
        match *self {
            Self::Keep => true,
            Self::Across => false,
            Self::Step(index) => {
                steps[index].iter().any(|surface| (measured - surface.depth_at(at)).abs() <= (3.0 * surface.variance.sqrt()).max(4.0))
            }
            Self::Near { centre, offset, slope, tolerance } => (measured - offset - slope.dot(at - centre)).abs() <= tolerance,
        }
    }
}

pub(super) struct Orientation {
    columns: usize,
    rows: usize,
    pitch: P2,
    filters: Vec<Filter>,
    steps: Vec<[Surface; 2]>,
}

fn grid_size(size: P2) -> (usize, usize) {
    let mut pitch = EVIDENCE_PITCH;
    loop {
        let count = |length: f64| (length / pitch).ceil().max(1.0) as usize;
        let (columns, rows) = (count(size.0), count(size.1));
        if columns.saturating_mul(rows) <= MAX_EVIDENCE_BINS {
            return (columns, rows);
        }
        // The extra minimum step also makes progress when only one axis needs bins.
        pitch *= ((columns as f64 * rows as f64 / MAX_EVIDENCE_BINS as f64).sqrt()).max(1.1);
    }
}

fn nearby_bins(index: usize, radius: usize, columns: usize, rows: usize) -> impl Iterator<Item = usize> {
    let (u, v) = (index % columns, index / columns);
    (v.saturating_sub(radius)..=(v + radius).min(rows - 1))
        .flat_map(move |row| (u.saturating_sub(radius)..=(u + radius).min(columns - 1)).map(move |col| row * columns + col))
}

#[derive(Clone, Copy)]
struct Surface {
    centre: P2,
    offset: f64,
    slope: P2,
    variance: f64,
}

impl Surface {
    fn new(e: &Evidence, slope: P2) -> Self {
        Self { centre: e.chart(), offset: e.depth(), slope, variance: e.residual_variance(slope) }
    }

    fn depth_at(&self, at: P2) -> f64 {
        self.offset + self.slope.dot(at - self.centre)
    }

    fn depth_gap(&self, other: &Self, at: P2) -> f64 {
        (self.depth_at(at) - other.depth_at(at)).abs()
    }

    fn continues(&self, other: &Self, at: P2) -> bool {
        self.depth_gap(other, at) <= (3.0 * (self.variance + other.variance).sqrt()).max(4.0)
    }

    fn matches_steep(&self, other: &Self, at: P2, noisy: bool) -> bool {
        if noisy {
            self.slope.dot(other.slope) > 0.0
                && self.depth_gap(other, at) <= (3.0 * (2.0 * self.variance.min(other.variance)).sqrt()).max(4.0)
        } else {
            self.continues(other, at)
        }
    }

    fn meets_shallow_bridge(&self, shallow: &Self, at: P2, noisy: bool) -> bool {
        // A sample covering both sides of a sharp crease can have an almost
        // horizontal mean slope. Require residual consistent with the nearby
        // measured plane before using it as a shallow connecting surface.
        shallow.variance <= 2.0 * self.variance.max((4.0_f64 / 3.0).powi(2)) && self.joins_wall(shallow, at, noisy)
    }

    fn filter(self) -> Filter {
        let Self { centre, offset, slope, variance } = self;
        Filter::Near { centre, offset, slope, tolerance: (3.0 * variance.sqrt()).max(4.0) }
    }

    fn joins_wall(&self, wall: &Self, at: P2, noisy: bool) -> bool {
        // Allow uncertainty from a noisy fit, bounded by the independent wall.
        let variance = if noisy { wall.variance + wall.variance.min(self.variance) } else { wall.variance };
        self.depth_gap(wall, at) <= (3.0 * variance.sqrt()).max(4.0)
    }
}

#[derive(Clone, Copy)]
struct WallReference {
    plane: Surface,
    count: f64,
    chart_scatter: [f64; 3],
}

impl WallReference {
    fn new(plane: Surface, evidence: &[&Evidence], fit_origin: P2, pitch: P2) -> Self {
        let mut count = 0.0;
        let mut chart_scatter = [0.0; 3];
        for e in evidence {
            let from_fit_origin = e.chart() - fit_origin;
            let weight = 1.0 / (1.0 + (from_fit_origin.0 / pitch.0).powi(2) + (from_fit_origin.1 / pitch.1).powi(2));
            let (n, P2(u, v)) = (f64::from(e.count), e.chart() - plane.centre);
            count += weight * n;
            chart_scatter[0] += weight * (e.squares[0] + n * u * u);
            chart_scatter[1] += weight * (e.squares[1] + n * v * v);
            chart_scatter[2] += weight * (e.cross[0] + n * u * v);
        }
        Self { plane, count, chart_scatter }
    }

    fn depth_at(&self, at: P2) -> f64 {
        self.plane.depth_at(at)
    }

    fn error_variance_at(&self, at: P2) -> f64 {
        // Depth confidence falls outside the chart footprint of the samples
        // used to estimate the independent wall plane.
        let P2(u, v) = at - self.plane.centre;
        let [uu, vv, uv] = self.chart_scatter;
        let determinant = uu * vv - uv * uv;
        let leverage = if determinant > 0.0 { (vv * u * u + uu * v * v - 2.0 * uv * u * v) / determinant } else { f64::INFINITY };
        self.plane.variance * (1.0 / self.count + leverage)
    }
}

#[derive(Default)]
struct WallAttachments {
    first: Option<P2>,
    angles: [f64; 2],
}

impl WallAttachments {
    fn add(&mut self, direction: P2) -> bool {
        let first = *self.first.get_or_insert(direction);
        let angle = (first.0 * direction.1 - first.1 * direction.0).atan2(first.dot(direction));
        let opposite = 2.0 * std::f64::consts::PI / 3.0;
        if angle.abs() > opposite {
            return true;
        }
        // Directions within 120° of the first fit in one unwrapped interval.
        // Its extremes establish an opposing pair without storing contacts.
        self.angles[0] = self.angles[0].min(angle);
        self.angles[1] = self.angles[1].max(angle);
        let span = self.angles[1] - self.angles[0];
        span > opposite && span < 2.0 * opposite
    }
}

#[derive(Clone, Copy)]
struct WallObservations<'a> {
    wall: &'a [Option<Surface>],
    evidence: &'a [Evidence],
    outside: &'a [bool],
    footprints: &'a [bool],
}

#[derive(Default)]
struct StepFitScratch<'a> {
    ordered: Vec<(f64, usize)>,
    group: Vec<&'a Evidence>,
}

struct DenseCrossings {
    buffer: Vec<bool>,
    wall_surface: Vec<Option<Surface>>,
    projecting: Vec<bool>,
    raised_step: Option<[Surface; 2]>,
}

struct ProjectionFront {
    visited: Vec<bool>,
    cells: Vec<usize>,
}

impl ProjectionFront {
    fn new(count: usize) -> Self {
        Self { visited: vec![false; count], cells: Vec::new() }
    }

    fn reset(&mut self, seed: &[usize]) {
        for &i in &self.cells {
            self.visited[i] = false;
        }
        self.cells.clear();
        for &i in seed {
            self.add(i);
        }
    }

    fn add(&mut self, index: usize) {
        self.visited[index] = true;
        self.cells.push(index);
    }
}

impl Orientation {
    fn nearby(&self, index: usize, radius: usize) -> impl Iterator<Item = usize> {
        nearby_bins(index, radius, self.columns, self.rows)
    }

    fn shared_boundary(&self, i: usize, j: usize) -> P2 {
        let u = (i % self.columns + j % self.columns + 1) as f64 * 0.5 * self.pitch.0;
        let v = (i / self.columns + j / self.columns + 1) as f64 * 0.5 * self.pitch.1;
        P2(u, v)
    }

    fn observed_attachment(&self, i: usize, j: usize, e: &Evidence, surface: &Surface, wall: &Surface, boundary: P2) -> bool {
        let ((u, v), (ju, jv)) = ((i % self.columns, i / self.columns), (j % self.columns, j / self.columns));
        let axis = surface.slope.unit();
        let edge = if u != ju && (v == jv || axis.0.abs() >= axis.1.abs()) { usize::from(u < ju) } else { 2 + usize::from(v < jv) };
        // At a bend the bin's regression can miss its boundary depth. Check
        // actual returns in the adjoining quarter against the accepted wall.
        e.edge_depths[edge].mean().is_some_and(|depth| {
            (depth - wall.depth_at(boundary)).abs() <= (3.0 * wall.variance.sqrt()).max(4.0)
                && (depth - surface.depth_at(boundary)).abs() <= (3.0 * surface.variance.sqrt()).max(4.0)
        })
    }

    fn face_edge(&self, i: usize, j: usize) -> Option<usize> {
        let ((u, v), (ju, jv)) = ((i % self.columns, i / self.columns), (j % self.columns, j / self.columns));
        if v == jv && u != ju {
            Some(usize::from(u < ju))
        } else if u == ju && v != jv {
            Some(2 + usize::from(v < jv))
        } else {
            None
        }
    }

    fn meets_at_crest(&self, i: usize, j: usize, surface: Surface, other: Surface, evidence: &[Evidence]) -> bool {
        let Some(edge) = self.face_edge(i, j) else { return false };
        if surface.slope.dot(other.slope) >= 0.0 {
            return false;
        }
        let d = other.centre - surface.centre;
        if surface.slope.dot(d) * other.slope.dot(d) >= 0.0 {
            return false;
        }
        // Opposite noisy flanks meet only where both the fitted and observed edge depths agree.
        let tolerance = (3.0 * (2.0 * surface.variance.min(other.variance)).sqrt()).max(4.0);
        let boundary = self.shared_boundary(i, j);
        if surface.depth_gap(&other, boundary) > tolerance {
            return false;
        }
        let (Some(a), Some(b)) = (evidence[i].edge_depths[edge].mean(), evidence[j].edge_depths[edge ^ 1].mean()) else { return false };
        (a - b).abs() <= tolerance
    }

    fn retain_ridge_crests(
        &self,
        evidence: &[Evidence],
        steep: &[Option<Surface>],
        wall: &[Option<Surface>],
        buffer: &[bool],
        kept: &mut [Option<Surface>],
    ) {
        // A cell covering the crest can average to a shallow slope. Retain its own
        // surface only when measured edges join opposing, already retained flanks.
        for (i, candidate) in wall.iter().enumerate() {
            let Some(candidate) = *candidate else { continue };
            if buffer[i] || kept[i].is_some() || !evidence[i].connected_footprint() {
                continue;
            }
            let mut sides = WallAttachments::default();
            for j in self.nearby(i, 1) {
                let Some(flank) = steep[j].filter(|_| kept[j].is_some()) else { continue };
                let Some(edge) = self.face_edge(i, j) else { continue };
                let Some(observed) = evidence[i].edge_depths[edge].mean() else { continue };
                let shift = candidate.centre - flank.centre;
                if flank.slope.dot(shift) <= 0.0 {
                    continue;
                }
                let boundary = self.shared_boundary(i, j);
                let pitch = if edge < 2 { self.pitch.0 } else { self.pitch.1 };
                let across = if edge < 2 { flank.slope.0 } else { flank.slope.1 };
                let tolerance = (3.0 * flank.variance.sqrt()).max(4.0) + 0.125 * pitch * across.abs();
                if (observed - flank.depth_at(boundary)).abs() <= tolerance && sides.add(flank.slope.unit()) {
                    kept[i] = Some(candidate);
                    break;
                }
            }
        }
    }

    fn observed_descent_to_wall(
        &self,
        reference: Surface,
        direction: P2,
        front: &[usize],
        surfaces: &[Option<Surface>],
        observations: WallObservations<'_>,
    ) -> (Vec<usize>, Vec<usize>) {
        let WallObservations { wall, evidence, outside, footprints } = observations;
        let mut shoulders = Vec::new();
        let mut opposite_wall = Vec::new();
        let tolerance = (3.0 * reference.variance.sqrt()).max(4.0);
        for &i in front {
            let Some(top) = wall[i].filter(|_| footprints[i]) else { continue };
            let rise = top.offset - reference.depth_at(top.centre);
            for j in self.nearby(i, 1) {
                let Some(edge) = self.face_edge(i, j) else { continue };
                let step = (evidence[j].chart() - top.centre).unit();
                if step.dot(direction) >= -0.5 {
                    continue;
                }
                let mut at = i;
                let mut height = rise;
                let mut path = [0; SUPPORT_RADII[SUPPORT_RADII.len() - 1]];
                let mut between_levels = false;
                for k in 0..path.len() {
                    let Some(next) = self.nearby(at, 1).find(|&j| self.face_edge(at, j) == Some(edge)) else { break };
                    let (Some(a), Some(b)) = (surfaces[at], surfaces[next]) else { break };
                    let next_height = b.offset - reference.depth_at(b.centre);
                    if next_height > height + tolerance
                        || next_height < -tolerance
                        || !(a.continues(&b, self.shared_boundary(at, next)) || self.observed_crest_transition(next, at, b, a, evidence))
                    {
                        break;
                    }
                    if next_height <= tolerance && outside[next] && footprints[next] && between_levels {
                        shoulders.extend_from_slice(&path[..k]);
                        opposite_wall.push(next);
                        break;
                    }
                    if next_height > tolerance && next_height < rise - tolerance {
                        between_levels = true;
                    }
                    path[k] = next;
                    at = next;
                    height = next_height;
                }
            }
        }
        (shoulders, opposite_wall)
    }

    fn independently_supported_wall(&self, wall: &[Option<Surface>], near_steep: &[bool], buffer: &[bool]) -> Vec<bool> {
        // Propagate from wall observations outside the steep neighborhood only
        // when adjoining surface estimates meet at their shared boundary.
        let mut supported: Vec<_> = wall.iter().enumerate().map(|(i, surface)| surface.is_some() && !near_steep[i] && !buffer[i]).collect();
        let mut queue: Vec<_> = (0..wall.len()).filter(|&i| supported[i]).collect();
        let mut cursor = 0;
        while let Some(&i) = queue.get(cursor) {
            cursor += 1;
            let Some(surface) = &wall[i] else { continue };
            for j in self.nearby(i, 1) {
                if !supported[j] && wall[j].as_ref().is_some_and(|neighbor| surface.continues(neighbor, self.shared_boundary(i, j))) {
                    supported[j] = true;
                    queue.push(j);
                }
            }
        }
        supported
    }

    fn wall_footprints(&self, evidence: &[Evidence], wall: &[Option<Surface>]) -> Vec<bool> {
        let covered: Vec<_> = evidence.iter().zip(wall).map(|(e, plane)| plane.is_some() && self.covered_cell(e)).collect();
        wall.iter()
            .enumerate()
            .map(|(i, surface)| {
                let Some(surface) = surface else { return false };
                if !covered[i] {
                    return false;
                }
                self.nearby(i, 1)
                    .filter(|&j| j != i && covered[j])
                    .filter(|&j| {
                        wall[j]
                            .as_ref()
                            .is_some_and(|other| surface.continues(other, surface.centre) && surface.continues(other, other.centre))
                    })
                    .take(2)
                    .count()
                    >= 2
            })
            .collect()
    }

    fn buffer_depth_overlaps(&self, evidence: &[Evidence], near_steep: &[bool], buffer: &mut [bool], band_width: f64) {
        let overlaps: Vec<_> = evidence.iter().map(|e| e.separated_depths(band_width)).collect();
        for (i, &overlaps_here) in overlaps.iter().enumerate() {
            if overlaps_here && self.nearby(i, 1).filter(|&j| overlaps[j]).count() >= 3 && self.nearby(i, 8).any(|j| near_steep[j]) {
                for j in self.nearby(i, 2) {
                    buffer[j] = true;
                }
            }
        }
    }

    fn buffer_clipped_extension(&self, index: usize, source: Surface, evidence: &[Evidence], buffer: &mut [bool]) {
        // A narrow strip beyond the detected bins can still belong to the same
        // sampled plane, even when clipping leaves too little slope to measure.
        let axis = source.slope.unit();
        let pitch = self.pitch.0.min(self.pitch.1);
        for j in self.nearby(index, 2) {
            let neighbor = &evidence[j];
            if buffer[j] || neighbor.count == 0 || neighbor.spread_along(axis) >= pitch * 0.25 {
                continue;
            }
            let shift = neighbor.chart() - source.centre;
            let residual = neighbor.depth() - source.depth_at(neighbor.chart());
            if shift.dot(axis).abs() >= pitch * 0.6 && residual.powi(2) + neighbor.residual_variance(source.slope) < 9.0 * source.variance {
                buffer[j] = true;
            }
        }
    }

    fn wall_beyond_shoulder(
        &self,
        component: &[usize],
        surfaces: &[Option<Surface>],
        wall: &[Option<Surface>],
        outside: &[bool],
        footprints: &[bool],
    ) -> Vec<(usize, P2)> {
        let mut contacts = Vec::new();
        // A transition inside a bin can hide the contact. Accept a measured
        // wall behind it only if the two fitted surfaces meet between them.
        for &i in component {
            let Some(surface) = surfaces[i] else { continue };
            if surface.slope.length() <= WALL_SLOPE {
                continue;
            }
            for j in self.nearby(i, 2).filter(|&j| footprints[j] && outside[j]) {
                let Some(anchor) = wall[j] else { continue };
                let axis = (surface.slope - anchor.slope).unit();
                let shift = anchor.centre - surface.centre;
                let towards_wall = -shift.dot(axis);
                let tangent = P2(-axis.1, axis.0);
                if towards_wall > shift.dot(tangent).abs()
                    && surface.offset > anchor.depth_at(surface.centre)
                    && surface.depth_at(anchor.centre) <= anchor.offset
                {
                    contacts.push((j, axis * -1.0));
                }
            }
        }
        contacts
    }

    fn attached_wall_reference(
        &self,
        component: &[usize],
        attachments: &mut Vec<usize>,
        observations: WallObservations<'_>,
        seed: Option<Surface>,
    ) -> Option<WallReference> {
        let WallObservations { wall, evidence, outside, footprints } = observations;
        attachments.sort_unstable();
        attachments.dedup();
        let centre = component.iter().fold(P2(0.0, 0.0), |sum, &i| sum + evidence[i].chart()) * (1.0 / component.len() as f64);
        let seed = seed.or_else(|| {
            attachments.iter().filter_map(|&i| wall[i]).min_by(|a, b| (a.centre - centre).length().total_cmp(&(b.centre - centre).length()))
        })?;
        let mut candidates = Vec::new();
        for &i in attachments.iter() {
            let Some(attachment) = wall[i] else { continue };
            if !seed.continues(&attachment, attachment.centre) {
                continue;
            }
            candidates.extend(
                self.nearby(i, 4)
                    .filter(|&j| outside[j] && footprints[j] && wall[j].is_some_and(|s| s.continues(&attachment, attachment.centre))),
            );
        }
        candidates.sort_unstable();
        candidates.dedup();
        if candidates.len() < 3 {
            return None;
        }
        // Mixed cells can agree at a single chart position yet tilt the
        // independent wall estimate when pooled with clean footprints.
        let mut roughness: Vec<_> = candidates.iter().map(|&i| evidence[i].wall_roughness()).collect();
        roughness.sort_unstable_by(f64::total_cmp);
        let max_roughness = 2.0 * roughness[roughness.len() / 4] + 3.0;
        let neighbors: Vec<_> = candidates.into_iter().map(|i| &evidence[i]).filter(|e| e.wall_roughness() <= max_roughness).collect();
        if neighbors.len() < 3 {
            return None;
        }
        let fit_origin = centre;
        let Filter::Near { centre, offset, slope, tolerance } = Filter::fit(fit_origin, self.pitch, &neighbors, false) else {
            return None;
        };
        let plane = Surface { centre, offset, slope, variance: (tolerance / 3.0).powi(2) };
        Some(WallReference::new(plane, &neighbors, fit_origin, self.pitch))
    }

    fn projecting_depth(peak: f64, at: P2, evidence: &Evidence, surface: Surface, wall: WallReference) -> bool {
        let height = peak.min(surface.depth_at(at)) - wall.depth_at(at);
        let count = f64::from(evidence.count);
        let narrow = evidence.scatters()[0].max(count);
        let delta = at - surface.centre;
        let error = (surface.variance * (1.0 / count + delta.dot(delta) / narrow) + wall.error_variance_at(at)).sqrt();
        ((height - 3.0 * error) * EVIDENCE_SCALE).round() > MAX_WALL_RELIEF * EVIDENCE_SCALE
    }

    fn observed_projection(
        &self,
        index: usize,
        evidence: &[Evidence],
        surfaces: &[Option<Surface>],
        surface: Surface,
        wall: WallReference,
    ) -> bool {
        // Bound the highest measured return by the fitted surface and its uncertainty.
        let [peak, u, v] = evidence[index].peak;
        let at = P2(u, v);
        if ((peak - wall.depth_at(at)) * EVIDENCE_SCALE).round() <= MAX_WALL_RELIEF * EVIDENCE_SCALE {
            return false;
        }
        // The fitted depth at the mean sample position keeps a curved surface's
        // extrapolation toward its highest return from establishing the projection.
        if Self::projecting_depth(peak, at, &evidence[index], surface, wall)
            && Self::projecting_depth(surface.offset, surface.centre, &evidence[index], surface, wall)
        {
            return true;
        }

        // A cell spanning a sharp crest averages its flanks. Require two independently
        // sampled planes with distinct rising slopes to corroborate that measured crest.
        let mut slopes = [P2(0.0, 0.0); 8];
        let mut supported = 0;
        for i in self.nearby(index, 1).filter(|&i| i != index) {
            let Some(flank) = surfaces[i] else { continue };
            if flank.slope.length() > WALL_SLOPE
                && flank.slope.dot(at - flank.centre) > 0.0
                && (flank.depth_at(at) - peak).abs() <= (3.0 * flank.variance.sqrt()).max(4.0)
                && Self::projecting_depth(peak, at, &evidence[i], flank, wall)
            {
                if slopes[..supported].iter().any(|&slope| (slope - flank.slope).length() > WALL_SLOPE) {
                    return true;
                }
                slopes[supported] = flank.slope;
                supported += 1;
            }
        }
        false
    }

    fn observed_crest_transition(&self, i: usize, j: usize, surface: Surface, next: Surface, evidence: &[Evidence]) -> bool {
        let Some(edge) = self.face_edge(i, j) else { return false };
        if surface.slope.length() <= WALL_SLOPE
            || next.slope.length() > WALL_SLOPE
            || surface.slope.dot(next.centre - surface.centre) <= 0.0
        {
            return false;
        }
        let (Some(a), Some(b)) = (evidence[i].edge_depths[edge].mean(), evidence[j].edge_depths[edge ^ 1].mean()) else { return false };
        let (pitch, slope) = if edge < 2 { (self.pitch.0, surface.slope.0) } else { (self.pitch.1, surface.slope.1) };
        let tolerance = (3.0 * next.variance.sqrt()).max(4.0) + 0.125 * pitch * slope.abs();
        (a - b).abs() <= tolerance
    }

    fn confirms_deep_front(
        &self,
        front: &ProjectionFront,
        reference: WallReference,
        evidence: &[Evidence],
        surfaces: &[Option<Surface>],
    ) -> bool {
        let deep = |i: usize| {
            front.visited[i]
                && surfaces[i].is_some_and(|s| {
                    s.slope.length() <= WALL_SLOPE && Self::projecting_depth(s.offset, s.centre, &evidence[i], s, reference)
                })
        };
        front.cells.iter().any(|&i| deep(i) && self.nearby(i, 1).any(|j| self.face_edge(i, j).is_some() && deep(j)))
    }

    fn sampled_surface(evidence: &Evidence) -> Option<Surface> {
        (evidence.count >= MIN_DENSE_RETURNS && evidence.connected_footprint()).then(|| Surface::new(evidence, evidence.measured_slope()))
    }

    fn bowed_crest(
        &self,
        front: &ProjectionFront,
        reference: Surface,
        evidence: &[Evidence],
        eligible: &impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let rise = |s: Surface| s.offset - reference.depth_at(s.centre);
        let highest = front.cells.iter().filter_map(|&i| Self::sampled_surface(&evidence[i])).map(rise).max_by(f64::total_cmp)?;
        // Each candidate uses at most five consecutive evidence bins along a chart direction.
        let noise = (3.0 * reference.variance.sqrt()).max(4.0);
        for &i in &front.cells {
            let at = (i % self.columns, i / self.columns);
            for (dx, dy) in [(1_i32, 0_i32), (0, 1), (1, 1), (1, -1)] {
                let direction = P2(f64::from(dx) * self.pitch.0, f64::from(dy) * self.pitch.1).unit();
                let index_at = |step: i32| {
                    let u = at.0.checked_add_signed((dx * step) as isize)?;
                    let v = at.1.checked_add_signed((dy * step) as isize)?;
                    (u < self.columns && v < self.rows).then(|| v * self.columns + u)
                };
                for crest_width in [1, 2] {
                    let indices = [-1, 0, crest_width, crest_width + 1].map(index_at);
                    let [Some(a), Some(b), Some(c), Some(d)] = indices else { continue };
                    let cells = [a, b, c, d];
                    if cells.iter().any(|&j| !eligible(j)) {
                        continue;
                    }
                    let [Some(s_a), Some(s_b), Some(s_c), Some(s_d)] = cells.map(|j| Self::sampled_surface(&evidence[j])) else { continue };
                    let [m_a, m_b, m_c, m_d] = [s_a, s_b, s_c, s_d].map(|s| s.slope.dot(direction));
                    let [v_a, v_b, v_c, v_d] = std::array::from_fn(|k| {
                        let e = &evidence[cells[k]];
                        [s_a, s_b, s_c, s_d][k].variance / e.scatters()[0].max(f64::from(e.count))
                    });
                    if m_a <= m_b + 3.0 * (v_a + v_b).sqrt()
                        || m_b <= 3.0 * v_b.sqrt()
                        || m_c >= -3.0 * v_c.sqrt()
                        || m_d >= m_c - 3.0 * (v_c + v_d).sqrt()
                    {
                        continue;
                    }
                    if m_a < 0.8 * s_a.slope.length() || -m_d < 0.8 * s_d.slope.length() {
                        continue;
                    }
                    if m_a - m_b < 0.8 * (s_a.slope - s_b.slope).length() || m_c - m_d < 0.8 * (s_c.slope - s_d.slope).length() {
                        continue;
                    }
                    // A sharp crest concentrates the slope change between the two inner
                    // cells. A sampled bow also turns progressively along its flanks.
                    let central_curvature = (m_b - m_c) / (s_b.centre - s_c.centre).length();
                    let outer_curvature =
                        ((m_a - m_b) / (s_a.centre - s_b.centre).length()).max((m_c - m_d) / (s_c.centre - s_d.centre).length());
                    if central_curvature > 3.0 * outer_curvature {
                        continue;
                    }
                    let central_height = rise(s_b).max(rise(s_c));
                    let central_drop = m_b.abs().min(m_c.abs()) * (s_b.centre - s_c.centre).length() * 0.5;
                    if central_height + central_drop + noise < highest {
                        continue;
                    }
                    let mut previous = s_a;
                    let smooth = (0..=crest_width + 1).all(|step| {
                        let Some(index) = index_at(step).filter(|&j| eligible(j)) else { return false };
                        let Some(next) = Self::sampled_surface(&evidence[index]) else { return false };
                        let midpoint = (previous.centre + next.centre) * 0.5;
                        let agrees = previous.continues(&next, midpoint);
                        previous = next;
                        agrees
                    });
                    if !smooth {
                        continue;
                    }
                    // Blending a planar shoulder into a flat front can change
                    // the measured slope once. A sampled bow must keep turning.
                    let keeps_turning = |outer: i32, inner: Surface, component: f64, variance: f64, sign: f64| {
                        let Some(i) = index_at(outer).filter(|&j| eligible(j)) else { return false };
                        let e = &evidence[i];
                        let Some(surface) = Self::sampled_surface(e) else { return false };
                        let delta = sign * (surface.slope.dot(direction) - component);
                        let variation = surface.variance / e.scatters()[0].max(f64::from(e.count));
                        delta > 3.0 * (variation + variance).sqrt()
                            && (surface.slope - inner.slope).length() * 0.8 <= delta
                            && surface.continues(&inner, (surface.centre + inner.centre) * 0.5)
                    };
                    // A rounded toe flattens over two measured cells while both
                    // cells still descend. A planar shoulder has at most one
                    // mixed cell at the transition to the surrounding wall.
                    let has_curved_toe = |index, outer: Surface, outward: P2| {
                        let measured_outward = (reference.slope - outer.slope).unit();
                        let slope_variance = |index: usize, s: Surface| {
                            let e = &evidence[index];
                            s.variance / e.scatters()[0].max(f64::from(e.count))
                        };
                        // A diagonal transect can advance through staggered
                        // horizontal and vertical neighbors at half its pitch.
                        let run_in = |ahead: P2| ahead.dot(outward) > 0.65 * ahead.length();
                        let gradient = -(outer.slope - reference.slope).dot(outward);
                        let pitch = self.pitch.0.min(self.pitch.1);
                        let footprint_width = outward.0.abs() * self.pitch.0 + outward.1.abs() * self.pitch.1;
                        let outer_variance = slope_variance(index, outer);
                        self.nearby(index, 1).filter(|&j| eligible(j)).any(|j| {
                            let Some(next) = Self::sampled_surface(&evidence[j]) else { return false };
                            let delta = next.centre - outer.centre;
                            let next_gradient = -(next.slope - reference.slope).dot(outward);
                            let next_variance = slope_variance(j, next);
                            if !run_in(delta) || delta.dot(outward) > 1.6 * pitch || next_gradient > gradient + next_variance.sqrt() {
                                return false;
                            }
                            self.nearby(j, 1).filter(|&k| eligible(k)).any(|k| {
                                let Some(last) = Self::sampled_surface(&evidence[k]) else { return false };
                                let last_gradient = -(last.slope - reference.slope).dot(outward);
                                let last_variance = slope_variance(k, last);
                                let beyond = last.centre - next.centre;
                                let total = last.centre - outer.centre;
                                // Follow the measured flank across a full projected bin.
                                // Smaller advances can sample a single mixed toe twice.
                                run_in(beyond)
                                    && beyond.dot(outward) <= 1.6 * pitch
                                    && total.dot(measured_outward) > 0.97 * total.length()
                                    && total.dot(outward) >= 0.95 * footprint_width
                                    && last_gradient > 3.0 * last_variance.sqrt()
                                    && next_gradient - last_gradient > 3.0 * (next_variance + last_variance).sqrt()
                                    && (gradient - last_gradient) > 3.0 * (outer_variance + last_variance).sqrt()
                                    && rise(last) > -4.0
                                    && outer.continues(&next, (outer.centre + next.centre) * 0.5)
                                    && next.continues(&last, (next.centre + last.centre) * 0.5)
                            })
                        })
                    };
                    if keeps_turning(-2, s_a, m_a, v_a, 1.0)
                        || keeps_turning(crest_width + 2, s_d, m_d, v_d, -1.0)
                        || has_curved_toe(a, s_a, direction * -1.0)
                        || has_curved_toe(d, s_d, direction)
                    {
                        return Some(i);
                    }
                }
            }
        }
        None
    }

    fn retain_bow(
        &self,
        crest: usize,
        reference: Surface,
        evidence: &[Evidence],
        eligible: &impl Fn(usize) -> bool,
        front: &mut ProjectionFront,
        bowed: &mut [bool],
    ) {
        if bowed[crest] {
            return;
        }
        front.reset(&[crest]);
        let noise = (3.0 * reference.variance.sqrt()).max(4.0);
        let mut cursor = 0;
        while let Some(&i) = front.cells.get(cursor) {
            cursor += 1;
            let Some(surface) = Self::sampled_surface(&evidence[i]) else { continue };
            bowed[i] = true;
            for j in self.nearby(i, 1) {
                // Each observed bow bin is recovered at most once in the chart.
                if front.visited[j] || bowed[j] || !eligible(j) {
                    continue;
                }
                let Some(next) = Self::sampled_surface(&evidence[j]) else { continue };
                let rise = next.offset - reference.depth_at(next.centre);
                let boundary = self.shared_boundary(i, j);
                if rise > noise && surface.depth_gap(&next, boundary) <= (3.0 * (2.0 * surface.variance.min(next.variance)).sqrt()).max(4.0)
                {
                    front.add(j);
                }
            }
        }
    }

    fn projection_patch(
        &self,
        component: &[usize],
        reference: WallReference,
        evidence: &[Evidence],
        surfaces: &[Option<Surface>],
        front: &mut ProjectionFront,
        confirmed_shape: bool,
    ) -> bool {
        front.reset(component);
        let noise = (3.0 * reference.plane.variance.sqrt()).max(4.0);
        let mut deep = false;
        let mut cursor = 0;
        while let Some(&i) = front.cells.get(cursor) {
            cursor += 1;
            let Some(surface) = surfaces[i] else { continue };
            let rise = surface.offset - reference.depth_at(surface.centre);
            if confirmed_shape || surface.slope.length() <= WALL_SLOPE {
                deep = deep || self.observed_projection(i, evidence, surfaces, surface, reference);
            }
            for j in self.nearby(i, 1) {
                if front.visited[j] {
                    continue;
                }
                let Some(next) = surfaces[j] else { continue };
                let next_rise = next.offset - reference.depth_at(next.centre);
                if next_rise > noise
                    && next_rise >= rise - noise
                    && (surface.continues(&next, self.shared_boundary(i, j))
                        || self.observed_crest_transition(i, j, surface, next, evidence))
                {
                    front.add(j);
                }
            }
        }
        deep
    }

    fn perpendicular_projection_reference(
        &self,
        index: usize,
        evidence: &[Evidence],
        wall: &[Option<Surface>],
        footprints: &[bool],
        buffer: &[bool],
    ) -> Option<(usize, usize)> {
        let side = &evidence[index];
        let shares_extent = |surface: Surface| {
            let depth = surface.depth_at(side.chart());
            let tolerance = (3.0 * surface.variance.sqrt()).max(4.0);
            depth >= side.min_depth - tolerance && depth <= side.min_depth + side.depth_span + tolerance
        };
        for low in self.nearby(index, 1).filter(|&i| footprints[i] && !buffer[i]) {
            let Some(reference) = wall[low].filter(|s| shares_extent(*s)) else { continue };
            for high in self.nearby(index, 1).filter(|&i| footprints[i] && !buffer[i]) {
                let Some(front) = wall[high].filter(|s| shares_extent(*s)) else { continue };
                let direction = (front.centre - side.chart()).unit();
                let toward_wall = (reference.centre - side.chart()).unit();
                let rise = front.offset - reference.depth_at(front.centre);
                if direction.dot(toward_wall) < -0.5 && rise > (3.0 * reference.variance.sqrt()).max(4.0) {
                    return Some((high, low));
                }
            }
        }
        None
    }

    fn covered_cell(&self, evidence: &Evidence) -> bool {
        let min_variance = (0.125 * self.pitch.0.min(self.pitch.1)).powi(2);
        evidence.count >= MIN_WALL_ANCHOR_RETURNS
            && evidence.connected_footprint()
            && evidence.scatters()[0] >= min_variance * f64::from(evidence.count)
    }

    /// Two dense planes can meet exactly on a bin boundary, so neither bin
    /// contains the square riser. Use measured returns on both facing edges.
    fn aligned_step(&self, evidence: &[Evidence]) -> Option<[Surface; 2]> {
        let mut upper_edge = Vec::new();
        let mut lower_edge = Vec::new();
        for (i, a) in evidence.iter().enumerate().filter(|(_, e)| e.count >= MIN_DENSE_RETURNS) {
            for (edge, j) in [(1, i + 1), (3, i + self.columns)] {
                if j >= evidence.len() || (edge == 1 && j.is_multiple_of(self.columns)) {
                    continue;
                }
                let b = &evidence[j];
                if b.count < MIN_DENSE_RETURNS
                    || (a.depth() - b.depth()).abs() + self.pitch.0.max(self.pitch.1) * WALL_SLOPE < MAX_WALL_RELIEF
                {
                    continue;
                }
                let (Some(a_edge), Some(b_edge)) = (a.edge_depths[edge].mean(), b.edge_depths[edge ^ 1].mean()) else { continue };
                let (left, right) = (Surface::new(a, a.measured_slope()), Surface::new(b, b.measured_slope()));
                let at = self.shared_boundary(i, j);
                let error = 3.0 * (left.variance / f64::from(a.count) + right.variance / f64::from(b.count)).sqrt();
                if left.slope.length() > WALL_SLOPE
                    || right.slope.length() > WALL_SLOPE
                    || left.depth_gap(&right, at) <= MAX_WALL_RELIEF + error
                    || (a_edge - b_edge).abs() + 0.25 * self.pitch.0.max(self.pitch.1) * WALL_SLOPE <= MAX_WALL_RELIEF
                    || !self.covered_cell(a)
                    || !self.covered_cell(b)
                {
                    continue;
                }
                let (high, low) = if left.depth_at(at) > right.depth_at(at) { (i, j) } else { (j, i) };
                upper_edge.push(high);
                lower_edge.push(low);
            }
        }
        let (Some(high), Some(low)) = (self.covered_plane(evidence, &upper_edge), self.covered_plane(evidence, &lower_edge)) else {
            return None;
        };
        let area = |plane| evidence.iter().filter(|e| self.covered_cell(e) && Self::on_step_plane(plane, e)).count();
        Some(if area(high) > area(low) { [high, low] } else { [low, high] })
    }

    fn select_step_face(
        &self,
        [main, minor]: [Surface; 2],
        evidence: &[Evidence],
        projecting: &[bool],
        buffer: &mut [bool],
        wall_surface: &mut [Option<Surface>],
    ) -> Vec<bool> {
        let sampled = |plane, e: &Evidence| e.count > 0 && Self::on_step_plane(plane, e);
        let mut hidden = vec![false; evidence.len()];
        for (i, e) in evidence.iter().enumerate().filter(|(_, e)| e.count != 0) {
            let at = e.chart();
            if main.depth_gap(&minor, at) <= MAX_WALL_RELIEF {
                continue;
            }
            if sampled(main, e) {
                if buffer[i] || projecting[i] {
                    wall_surface[i] = Some(main);
                    buffer[i] = false;
                }
                continue;
            }
            let depth = minor.depth_at(at);
            let margin = (3.0 * minor.variance.sqrt()).max(4.0) + minor.slope.length() * self.pitch.0.hypot(self.pitch.1);
            let observes_minor = e.min_depth <= depth + margin
                && e.min_depth + e.depth_span >= depth - margin
                && (sampled(minor, e) || self.nearby(i, 2).any(|j| sampled(minor, &evidence[j])));
            let major_depth = main.depth_at(at);
            let observed_side = (projecting[i] || buffer[i]) && (depth.min(major_depth)..=depth.max(major_depth)).contains(&e.depth());
            if !observes_minor && !observed_side {
                continue;
            }
            // In a cell shared by the two faces, accept only depths supported
            // by the main face. Farther away an unrelated return may cross its
            // extrapolated plane, without any main wall there to measure.
            if self.nearby(i, 1).any(|j| sampled(main, &evidence[j])) {
                wall_surface[i] = Some(main);
                buffer[i] = false;
            } else {
                hidden[i] = true;
            }
        }
        hidden
    }

    fn on_step_plane(plane: Surface, e: &Evidence) -> bool {
        let tolerance = (3.0 * plane.variance.sqrt()).max(4.0);
        (e.depth() - plane.depth_at(e.chart())).abs() <= tolerance && e.residual_variance(plane.slope) <= tolerance.powi(2)
    }

    /// Estimate a measured face with one vote per covered chart cell. The two
    /// depth populations can have very different scan densities.
    fn covered_plane(&self, evidence: &[Evidence], cells: &[usize]) -> Option<Surface> {
        if cells.len() < 3 {
            return None;
        }
        let median = |mut values: Vec<f64>| {
            let mid = values.len() / 2;
            *values.select_nth_unstable_by(mid, f64::total_cmp).1
        };
        let span = P2(self.columns as f64 * self.pitch.0, self.rows as f64 * self.pitch.1);
        let centre = span * 0.5;
        let slope = P2(
            median(cells.iter().map(|&i| evidence[i].measured_slope().0).collect()),
            median(cells.iter().map(|&i| evidence[i].measured_slope().1).collect()),
        );
        let offset = median(cells.iter().map(|&i| evidence[i].depth() - slope.dot(evidence[i].chart() - centre)).collect());
        let residual = |e: &Evidence| (e.depth() - offset - slope.dot(e.chart() - centre)).abs();
        let tolerance = (3.0 * median(cells.iter().map(|&i| residual(&evidence[i])).collect())).max(4.0);
        let support: Vec<_> = cells.iter().map(|&i| &evidence[i]).filter(|e| residual(e) <= tolerance).collect();
        let Filter::Near { centre, offset, slope, tolerance } = Filter::fit(centre, span, &support, false) else { return None };
        Some(Surface { centre, offset, slope, variance: (tolerance / 3.0).powi(2) })
    }

    fn matches_riser(&self, evidence: &[Evidence], at: P2, side: Surface, lower: Surface, raised: Surface) -> bool {
        let bounds = P2(self.columns as f64 * self.pitch.0, self.rows as f64 * self.pitch.1);
        if !(0.0..=bounds.0).contains(&at.0) || !(0.0..=bounds.1).contains(&at.1) {
            return false;
        }
        let (u, v) = self.cell(at);
        let sample = &evidence[v * self.columns + u];
        if !self.covered_cell(sample) {
            return false;
        }
        // Estimate the observed depth over the cell footprint. At a join,
        // evaluating only its centre would turn a sampled corner into a bend.
        let subcells = (0..16).filter(|i| sample.chart_occupancy & (1 << i) != 0).map(|i| {
            P2((u as f64 + (i % 4) as f64 * 0.25 + 0.125) * self.pitch.0, (v as f64 + (i / 4) as f64 * 0.25 + 0.125) * self.pitch.1)
        });
        let count = f64::from(sample.chart_occupancy.count_ones());
        let mean = subcells.clone().fold(P2(0.0, 0.0), |sum, p| sum + p) * (1.0 / count);
        let shift = sample.chart() - mean;
        let across_subcell = |gradient: P2| 0.125 * (gradient.0.abs() * self.pitch.0 + gradient.1.abs() * self.pitch.1);
        let lower_extent = across_subcell(side.slope - lower.slope);
        let raised_extent = across_subcell(side.slope - raised.slope);
        let mut total_depth = 0.0;
        let mut join_uncertainty = 0.0;
        for at in subcells.map(|p| p + shift) {
            let (riser, bottom, top) = (side.depth_at(at), lower.depth_at(at), raised.depth_at(at));
            total_depth += riser.max(bottom).min(top);
            if (riser - bottom).abs() <= lower_extent {
                join_uncertainty += lower_extent;
            }
            if (riser - top).abs() <= raised_extent {
                join_uncertainty += raised_extent;
            }
        }
        let noise = side.variance.max(lower.variance).max(raised.variance) / f64::from(sample.count);
        (sample.depth() - total_depth / count).abs() <= (3.0 * noise.sqrt()).max(4.0) + join_uncertainty / count
    }

    fn has_planar_riser(&self, evidence: &[Evidence], steep: &[Option<Surface>], raised: Surface, lower: Surface) -> bool {
        steep.iter().flatten().any(|side| {
            let origin = side.centre;
            let gradient = side.slope - lower.slope;
            let axis = gradient.unit();
            let below = (side.offset - lower.depth_at(origin)) / gradient.length();
            let above = (raised.depth_at(origin) - side.offset) / (side.slope - raised.slope).dot(axis);
            if !(below >= 0.0 && above >= 0.0 && below.is_finite() && above.is_finite()) {
                return false;
            }
            let pitch = self.pitch.0.min(self.pitch.1);
            let begin = origin - axis * below;
            let length = below + above;
            let samples = [-0.5 * pitch, 0.0, 0.25 * length, 0.5 * length, 0.75 * length, length, length + 0.5 * pitch];
            let tangent = P2(-axis.1, axis.0);
            let half_across = 0.5 * (tangent.0.abs() * self.pitch.0 + tangent.1.abs() * self.pitch.1);
            let matches =
                |shift| samples.iter().all(|&d| self.matches_riser(evidence, begin + axis * d + tangent * shift, *side, lower, raised));
            // A rounded shoulder can match the averaged depths in one chart
            // transect. Corroborate the same plane along the seam, where the
            // second transect must measure at least one other sloping cell.
            let primary = samples.map(|d| self.cell(begin + axis * d));
            let new_riser_cell = |shift| samples[2..5].iter().any(|&d| !primary.contains(&self.cell(begin + axis * d + tangent * shift)));
            matches(0.0) && [-half_across, half_across].into_iter().any(|shift| new_riser_cell(shift) && matches(shift))
        })
    }

    fn raised_step_reference(
        &self,
        evidence: &[Evidence],
        footprints: &[bool],
        projecting: &[bool],
        steep: &[Option<Surface>],
        square_contacts: &[(usize, usize, usize, P2)],
    ) -> Option<[Surface; 2]> {
        let covered = footprints.iter().filter(|&&b| b).count();
        let raised_cells: Vec<_> = (0..footprints.len()).filter(|&i| footprints[i] && projecting[i]).collect();
        if raised_cells.len() * 2 <= covered {
            return None;
        }
        let lower_cells: Vec<_> = (0..footprints.len()).filter(|&i| footprints[i] && !projecting[i]).collect();
        let (Some(raised), Some(lower)) = (self.covered_plane(evidence, &raised_cells), self.covered_plane(evidence, &lower_cells)) else {
            return None;
        };
        let raised_area = raised_cells.iter().filter(|&&i| Self::on_step_plane(raised, &evidence[i])).count();
        let lower_area = lower_cells.iter().filter(|&&i| Self::on_step_plane(lower, &evidence[i])).count();
        let deep_step = |at| raised.depth_at(at) - lower.depth_at(at) > MAX_WALL_RELIEF;
        if raised_area * 2 <= covered || lower_area < 3 || !deep_step(raised.centre) || !deep_step(lower.centre) {
            return None;
        }

        // Curved shoulders can approach the raised depth while still turning.
        // Count only measured planar coverage toward a majority of the entire
        // observed chart, which includes the transition between the two faces.
        let measured_area: u32 = evidence.iter().map(|e| e.chart_occupancy.count_ones()).sum();
        let planar_area: u32 = raised_cells
            .iter()
            .map(|&i| &evidence[i])
            .filter(|e| {
                let slope = e.measured_slope();
                let scatter = e.scatters()[0].max(f64::from(e.count));
                let variance = raised.variance + e.residual_variance(slope);
                let height_error = (variance / f64::from(e.count)).sqrt();
                let slope_error = (variance / scatter).sqrt();
                (e.depth() - raised.depth_at(e.chart())).abs() <= 3.0 * height_error && (slope - raised.slope).length() <= 3.0 * slope_error
            })
            .map(|e| e.chart_occupancy.count_ones())
            .sum();
        let square = || {
            square_contacts
                .iter()
                .any(|&(_, high, low, _)| Self::on_step_plane(raised, &evidence[high]) && Self::on_step_plane(lower, &evidence[low]))
        };
        (planar_area * 2 > measured_area || square() || self.has_planar_riser(evidence, steep, raised, lower)).then_some([raised, lower])
    }

    fn dense_crossing_buffers(
        &self,
        evidence: &[Evidence],
        detected: &[Option<Crossing>],
        crossing: &[bool],
        band_width: f64,
    ) -> DenseCrossings {
        let mut buffer = vec![false; evidence.len()];
        let mut wall_surface = vec![None; evidence.len()];
        let noisy = |i| matches!(detected[i], Some(Crossing::NoisyOblique(_)));
        let steep: Vec<_> = detected
            .iter()
            .enumerate()
            .map(|(i, detection)| match *detection {
                Some(Crossing::Oblique(slope) | Crossing::NoisyOblique(slope)) if crossing[i] && evidence[i].count >= MIN_DENSE_RETURNS => {
                    Some(Surface::new(&evidence[i], slope))
                }
                _ => None,
            })
            .collect();
        let perpendicular =
            |i: usize| matches!(detected[i], Some(Crossing::Perpendicular)) && crossing[i] && evidence[i].count >= MIN_DENSE_RETURNS;
        if steep.iter().all(Option::is_none) && !(0..evidence.len()).any(perpendicular) {
            return DenseCrossings { buffer, wall_surface, projecting: vec![false; evidence.len()], raised_step: None };
        }
        let mut near_steep = vec![false; evidence.len()];
        for (i, _) in steep.iter().enumerate().filter(|(_, s)| s.is_some()) {
            for j in self.nearby(i, 1) {
                near_steep[j] = true;
            }
        }
        self.buffer_depth_overlaps(evidence, &near_steep, &mut buffer, band_width);
        let wall: Vec<_> = evidence
            .iter()
            .enumerate()
            .map(|(i, e)| {
                if e.count < MIN_WALL_ANCHOR_RETURNS || detected[i].is_some() {
                    return None;
                }
                let slope = e.measured_slope();
                let variance = e.residual_variance(slope);
                let error = (variance / e.scatters()[0].max(f64::from(e.count))).sqrt();
                (slope.length() <= WALL_SLOPE + 3.0 * error).then(|| Surface::new(e, slope))
            })
            .collect();
        let wall_supported = self.independently_supported_wall(&wall, &near_steep, &buffer);
        let wall_footprints = self.wall_footprints(evidence, &wall);
        let shallow = |i: usize| wall[i].is_some_and(|plane| plane.slope.length() <= WALL_SLOPE);
        let internal_wall = |i: usize| near_steep[i] && wall_footprints[i] && (!wall_supported[i] || !shallow(i));
        let patch = |i: usize| steep[i].or_else(|| if internal_wall(i) { wall[i] } else { None });
        let outside: Vec<_> = near_steep.iter().zip(&buffer).map(|(&near, &buffered)| !near && !buffered).collect();
        let observations = WallObservations { wall: &wall, evidence, outside: &outside, footprints: &wall_footprints };
        let surfaces: Vec<_> = steep.iter().zip(&wall).map(|(&s, &w)| s.or(w)).collect();
        let mut visited = vec![false; evidence.len()];
        let mut projecting = vec![false; evidence.len()];
        let mut component = Vec::new();
        let mut front = ProjectionFront::new(evidence.len());
        let mut bowed = vec![false; evidence.len()];
        let can_bow = |i| !perpendicular(i);
        let mut bow_front = ProjectionFront::new(evidence.len());
        let mut main_wall = Vec::new();
        let mut wall_contacts = Vec::new();
        let mut shallow_supported = vec![false; evidence.len()];
        for start in 0..evidence.len() {
            if visited[start] || steep[start].is_none() {
                continue;
            }
            component.clear();
            main_wall.clear();
            wall_contacts.clear();
            component.push(start);
            visited[start] = true;
            let mut cursor = 0;
            let mut attachments = WallAttachments::default();
            let mut slope_moments = [0.0, 0.0, 0.0];
            let mut slopes = WallAttachments::default();
            let mut opposing_slopes = false;
            // Steep cells form a patch only if their measured planes meet.
            // Retain a continuous bend or ramp with wall attachments on
            // opposing sides. A clipped junction generally has one or none.
            while let Some(&i) = component.get(cursor) {
                cursor += 1;
                let Some(surface) = patch(i) else { continue };
                let axis = surface.slope.unit();
                if matches!(detected[i], Some(Crossing::Oblique(_))) {
                    opposing_slopes |= slopes.add(axis);
                    let weight = f64::from(evidence[i].count);
                    slope_moments[0] += weight * axis.0 * axis.0;
                    slope_moments[1] += weight * axis.1 * axis.1;
                    slope_moments[2] += weight * axis.0 * axis.1;
                }
                for j in self.nearby(i, 1) {
                    let boundary = self.shared_boundary(i, j);
                    if let Some(other) = patch(j) {
                        if visited[j] {
                            continue;
                        }
                        let continuous = match (steep[i].is_some(), steep[j].is_some()) {
                            (true, true) => {
                                surface.matches_steep(&other, boundary, noisy(i) || noisy(j))
                                    || (noisy(i) || noisy(j)) && self.meets_at_crest(i, j, surface, other, evidence)
                            }
                            (true, false) => {
                                if shallow(j) {
                                    surface.meets_shallow_bridge(&other, boundary, noisy(i))
                                } else {
                                    surface.matches_steep(&other, boundary, true) && axis.dot(other.slope) >= WALL_SLOPE
                                }
                            }
                            (false, true) => {
                                if shallow(i) {
                                    other.meets_shallow_bridge(&surface, boundary, noisy(j))
                                } else {
                                    other.matches_steep(&surface, boundary, true) && other.slope.unit().dot(surface.slope) >= WALL_SLOPE
                                }
                            }
                            (false, false) => surface.continues(&other, boundary),
                        };
                        if continuous {
                            visited[j] = true;
                            component.push(j);
                        }
                    } else if (i % self.columns == j % self.columns || i / self.columns == j / self.columns)
                        && (steep[i].is_some() || !shallow(i))
                        && shallow(j)
                        && wall_supported[j]
                        && wall_footprints[j]
                    {
                        let Some(anchor) = &wall[j] else { continue };
                        let side = (anchor.centre - surface.centre).dot(axis);
                        if side.abs() > 0.25 * self.pitch.0.min(self.pitch.1)
                            && evidence[j].spread_along(axis) > WALL_ATTACHMENT_SPREAD
                            && (surface.joins_wall(anchor, boundary, noisy(i))
                                || (noisy(i) || !shallow(i)) && self.observed_attachment(i, j, &evidence[i], &surface, anchor, boundary))
                        {
                            wall_contacts.push((axis * side.signum(), (anchor.centre - surface.centre).unit()));
                            if surface.offset - anchor.depth_at(surface.centre) > (3.0 * anchor.variance.sqrt()).max(4.0) {
                                main_wall.push(j);
                            }
                        }
                    }
                }
            }
            // For a patch with one dominant slope axis, only contacts across that
            // axis can establish that the surface rejoins the wall.
            let [uu, vv, uv] = slope_moments;
            let anisotropy = (uu - vv).hypot(2.0 * uv);
            let principal = if anisotropy > 0.75 * (uu + vv) {
                let broad = 0.5 * (uu + vv + anisotropy);
                let direction = if uu >= vv { P2(broad - vv, uv) } else { P2(uv, broad - uu) };
                Some(direction.unit())
            } else {
                None
            };
            let mut continues_wall = wall_contacts
                .iter()
                .any(|&(axis, towards_wall)| principal.is_none_or(|across| across.dot(towards_wall).abs() >= 0.5) && attachments.add(axis));
            let already_projecting = component.iter().all(|&i| projecting[i]);
            if !already_projecting && (main_wall.is_empty() || (opposing_slopes && !continues_wall)) {
                let contacts = self.wall_beyond_shoulder(&component, &surfaces, &wall, &outside, &wall_footprints);
                for (i, outward) in contacts {
                    main_wall.push(i);
                    if opposing_slopes {
                        continues_wall |= attachments.add(outward);
                    }
                }
            }
            let mut reference =
                if already_projecting { None } else { self.attached_wall_reference(&component, &mut main_wall, observations, None) };
            let mut deep = reference
                .is_some_and(|reference| self.projection_patch(&component, reference, evidence, &surfaces, &mut front, continues_wall));
            // The local contact is a starting point for the independent wall fit.
            // A returning patch can use coherent anchors along both of its shoulders.
            if !deep
                && continues_wall
                && let Some(initial) = reference
                && let Some(refined) = self.attached_wall_reference(&component, &mut main_wall, observations, Some(initial.plane))
            {
                reference = Some(refined);
                deep = self.projection_patch(&component, refined, evidence, &surfaces, &mut front, continues_wall);
            }
            if let Some(reference) = reference.filter(|_| !deep) {
                let plate = front
                    .cells
                    .iter()
                    .filter_map(|&i| wall[i].filter(|_| wall_footprints[i]))
                    .max_by(|a, b| (a.offset - reference.depth_at(a.centre)).total_cmp(&(b.offset - reference.depth_at(b.centre))));
                if let Some(plate) = plate
                    && let Some(anchor) = main_wall
                        .iter()
                        .filter_map(|&i| wall[i])
                        .min_by(|a, b| (a.centre - plate.centre).length().total_cmp(&(b.centre - plate.centre).length()))
                {
                    let direction = (anchor.centre - plate.centre).unit();
                    let (other_side, opposite_wall) =
                        self.observed_descent_to_wall(reference.plane, direction, &front.cells, &surfaces, observations);
                    if !other_side.is_empty() {
                        // Measure the front against both observed wall shoulders
                        // before classifying a noisy projection close to the limit.
                        main_wall.extend(opposite_wall);
                        let reference = self
                            .attached_wall_reference(&component, &mut main_wall, observations, Some(reference.plane))
                            .unwrap_or(reference);
                        deep = front
                            .cells
                            .iter()
                            .chain(&other_side)
                            .any(|&i| surfaces[i].is_some_and(|s| self.observed_projection(i, evidence, &surfaces, s, reference)));
                        for &i in front.cells.iter().chain(&other_side) {
                            if deep {
                                projecting[i] = true;
                                buffer[i] = true;
                            } else {
                                shallow_supported[i] = true;
                            }
                        }
                    }
                }
            }
            if let Some(reference) = reference.filter(|_| deep) {
                if let Some(crest) = self.bowed_crest(&front, reference.plane, evidence, &can_bow) {
                    self.retain_bow(crest, reference.plane, evidence, &can_bow, &mut bow_front, &mut bowed);
                }
                for &i in &front.cells {
                    projecting[i] = true;
                    buffer[i] = true;
                }
            }
            for &i in &component {
                if continues_wall && !deep && !already_projecting {
                    wall_surface[i] = patch(i);
                } else if let Some(source) = steep[i] {
                    for j in self.nearby(i, 1) {
                        buffer[j] = true;
                    }
                    if noisy(i) {
                        self.buffer_clipped_extension(i, source, evidence, &mut buffer);
                    }
                }
            }
        }
        let contacts: Vec<_> = (0..evidence.len())
            .filter(|&i| perpendicular(i))
            .filter_map(|i| {
                let (high, low) = self.perpendicular_projection_reference(i, evidence, &wall, &wall_footprints, &buffer)?;
                let direction = (evidence[low].chart() - evidence[high].chart()).unit();
                Some((i, high, low, direction))
            })
            .collect();
        let mut first_contact = vec![None; evidence.len()];
        let mut next_contact = Vec::new();
        for (c, &(_, high, _, _)) in contacts.iter().enumerate() {
            next_contact.push(first_contact[high].replace(c));
        }
        let mut handled = vec![false; contacts.len()];
        for (c, &(i, high, low, direction)) in contacts.iter().enumerate() {
            if handled[c] || projecting[high] {
                continue;
            }
            main_wall.clear();
            main_wall.push(low);
            let Some(reference) = self.attached_wall_reference(&[high], &mut main_wall, observations, None) else {
                continue;
            };
            let apparent_deep = self.projection_patch(&[high], reference, evidence, &surfaces, &mut front, false);
            let same_front: Vec<_> = front
                .cells
                .iter()
                .flat_map(|&high| std::iter::successors(first_contact[high], |&c| next_contact[c]))
                .map(|c| (c, &contacts[c]))
                .filter(|(_, (_, _, anchor, _))| wall[*anchor].is_some_and(|s| reference.plane.continues(&s, s.centre)))
                .collect();
            let opposing = same_front.iter().any(|(_, (_, _, _, side))| direction.dot(*side) < -0.5);
            if opposing {
                let centre = evidence[high].chart();
                let mut low_cells: Vec<_> = same_front.iter().map(|(_, (_, _, low, _))| *low).collect();
                low_cells.sort_unstable();
                low_cells.dedup();
                let anchor: Vec<_> = low_cells.iter().map(|&i| &evidence[i]).collect();
                let Filter::Near { centre, offset, slope, tolerance } = Filter::fit(centre, self.pitch, &anchor, false) else { continue };
                let base = Surface { centre, offset, slope, variance: (tolerance / 3.0).powi(2) };
                let mut summed_rise = 0.0;
                let mut variance = 0.0;
                let mut count = 0.0;
                for &j in &front.cells {
                    if let Some(top) = wall[j].filter(|_| wall_footprints[j]) {
                        let n = f64::from(evidence[j].count);
                        summed_rise += (top.offset - base.depth_at(top.centre)) * n;
                        variance += (top.variance + base.variance) * n;
                        count += n;
                    }
                }
                if count == 0.0 {
                    continue;
                }
                let deep = ((summed_rise - 3.0 * variance.sqrt()) / count * EVIDENCE_SCALE).round() > MAX_WALL_RELIEF * EVIDENCE_SCALE;
                for (k, &(edge, hi, _, _)) in same_front {
                    handled[k] = true;
                    if deep {
                        buffer[edge] = true;
                    } else if let Some(top) = wall[hi] {
                        let at = evidence[edge].chart();
                        let lo = base.depth_at(at);
                        let hi = top.depth_at(at);
                        let tol = (hi - lo).abs() * 0.5 + (3.0 * top.variance.max(base.variance).sqrt()).max(4.0);
                        buffer[edge] = false;
                        wall_surface[edge] = Some(Surface {
                            centre: at,
                            offset: (lo + hi) * 0.5,
                            slope: (top.slope + base.slope) * 0.5,
                            variance: (tol / 3.0).powi(2),
                        });
                    }
                }
                for &j in &front.cells {
                    if deep {
                        projecting[j] = true;
                        buffer[j] = true;
                    } else if !projecting[j] {
                        buffer[j] = false;
                        wall_surface[j] = surfaces[j];
                    }
                }
            } else if apparent_deep && self.confirms_deep_front(&front, reference, evidence, &surfaces) {
                for &target in &front.cells {
                    projecting[target] = true;
                    buffer[target] = true;
                }
                buffer[i] = true;
            }
        }
        for (i, supported) in shallow_supported.into_iter().enumerate() {
            if supported && !projecting[i] {
                buffer[i] = false;
                wall_surface[i] = surfaces[i];
            }
        }
        // Reinstall the observed bow after all crossing buffers have been applied.
        for (i, is_bow) in bowed.into_iter().enumerate() {
            if is_bow {
                buffer[i] = false;
                wall_surface[i] = Self::sampled_surface(&evidence[i]);
            }
        }
        self.retain_ridge_crests(evidence, &steep, &wall, &buffer, &mut wall_surface);
        let raised_step = self.raised_step_reference(evidence, &wall_footprints, &projecting, &steep, &contacts);
        DenseCrossings { buffer, wall_surface, projecting, raised_step }
    }

    fn fit_wall_step<'a>(
        &self,
        index: usize,
        evidence: &[Evidence],
        anchors: &[&'a Evidence],
        scratch: &mut StepFitScratch<'a>,
        max_roughness: f64,
        band_width: f64,
    ) -> Option<[Surface; 2]> {
        // Several wall footprints can support different depths at a square step.
        // Separate their measured planes before fitting across the mixed cell.
        let e = &evidence[index];
        let at = e.chart();
        let StepFitScratch { ordered, group } = scratch;
        ordered.clear();
        ordered.extend(
            anchors
                .iter()
                .enumerate()
                .filter(|(_, e)| e.count >= MIN_DENSE_RETURNS)
                .map(|(i, e)| (e.depth() + e.measured_slope().dot(at - e.chart()), i)),
        );
        ordered.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let split = (3..ordered.len().saturating_sub(2))
            .filter(|&i| ordered[i].0 - ordered[i - 1].0 > 2.0 * max_roughness)
            .max_by(|&a, &b| (ordered[a].0 - ordered[a - 1].0).total_cmp(&(ordered[b].0 - ordered[b - 1].0)))?;
        let mut fit = |footprints: &[(f64, usize)]| {
            group.clear();
            group.extend(footprints.iter().map(|&(_, i)| anchors[i]));
            let Filter::Near { centre, offset, slope, tolerance } = Filter::fit(at, self.pitch, group, false) else {
                return None;
            };
            let variance = (tolerance / 3.0).powi(2);
            let surface = Surface { centre, offset, slope, variance };
            let count = group.iter().map(|e| f64::from(e.count)).sum::<f64>();
            let delta = at - centre;
            let leverage = 1.0 + (delta.0 / self.pitch.0).powi(2) + (delta.1 / self.pitch.1).powi(2);
            (slope.length() <= WALL_SLOPE && variance.sqrt() <= max_roughness).then_some((surface, variance * leverage / count))
        };
        let (low, low_error) = fit(&ordered[..split])?;
        let (high, high_error) = fit(&ordered[split..])?;
        let separation = high.depth_at(at) - low.depth_at(at);
        if separation - 3.0 * (low_error + high_error).sqrt() > MAX_WALL_RELIEF {
            return None;
        }
        let spread = |surface: Surface| self.pitch.0 * surface.slope.0.abs() * 0.5 + self.pitch.1 * surface.slope.1.abs() * 0.5;
        let low_margin = max_roughness + spread(low);
        let high_margin = max_roughness + spread(high);
        // The two estimates must also match both measured extremes around a
        // gap in observed depth, as at a square drop instead of a sampled ramp.
        let near_step = self.nearby(index, 2).any(|i| {
            let neighbor = &evidence[i];
            if neighbor.count < MIN_DENSE_RETURNS {
                return false;
            }
            let at = neighbor.chart();
            let lower = low.depth_at(at);
            let upper = high.depth_at(at);
            let lo = ((lower + low_margin) / band_width).ceil() as i64;
            let hi = ((upper - high_margin) / band_width).floor() as i64;
            (lower - neighbor.min_depth).abs() <= 2.0 * low_margin
                && (upper - (neighbor.min_depth + neighbor.depth_span)).abs() <= 2.0 * high_margin
                && lo < hi
                && (lo..hi).all(|band| neighbor.depth_bands & (1 << (band & 63)) == 0)
        });
        near_step.then_some([low, high])
    }

    fn cell(&self, P2(u, v): P2) -> (usize, usize) {
        let (u, v) = ((u / self.pitch.0) as usize, (v / self.pitch.1) as usize);
        (u.min(self.columns - 1), v.min(self.rows - 1))
    }

    pub(super) fn measure(size: P2, points: impl Iterator<Item = (P2, f64)>) -> Self {
        let (columns, rows) = grid_size(size);
        let pitch = P2(size.0 / columns as f64, size.1 / rows as f64);
        let mut orientation = Self { columns, rows, pitch, filters: Vec::new(), steps: Vec::new() };
        let mut accumulators: Vec<_> = (0..columns * rows).map(|_| Accumulator::default()).collect();
        let band_width = (0.2 * pitch.0.min(pitch.1)).clamp(5.0, 15.0);
        let subcells_per_mm = P2(4.0 / pitch.0, 4.0 / pitch.1);
        for (at, offset) in points {
            let (u, v) = orientation.cell(at);
            let col = (((at.0 - u as f64 * pitch.0) * subcells_per_mm.0) as usize).min(3);
            let row = (((at.1 - v as f64 * pitch.1) * subcells_per_mm.1) as usize).min(3);
            accumulators[v * columns + u].observe(at, offset, band_width, row * 4 + col);
        }

        let evidence: Vec<_> = accumulators.into_iter().map(Accumulator::finish).collect();
        let detected: Vec<_> = evidence.iter().map(Evidence::crossing).collect();
        let crossing: Vec<_> = evidence.iter().zip(&detected).map(|(e, c)| c.is_some() && e.lateral_support()).collect();
        let DenseCrossings { buffer: mut dense_buffer, mut wall_surface, projecting, raised_step } =
            orientation.dense_crossing_buffers(&evidence, &detected, &crossing, band_width);
        let step = raised_step.or_else(|| orientation.aligned_step(&evidence));
        let hidden = step.map(|faces| orientation.select_step_face(faces, &evidence, &projecting, &mut dense_buffer, &mut wall_surface));
        let roughness: Vec<_> = evidence
            .iter()
            .enumerate()
            .map(|(i, e)| (e.count > 0 && detected[i].is_none() && !dense_buffer[i]).then(|| e.wall_roughness()))
            .collect();
        // A cell touching a crossing can contain both surfaces, hiding the
        // crossing in its average orientation. Check those neighbors against
        // local wall support when their returns are unusually rough as well.
        let mut affected = vec![false; evidence.len()];
        for (index, _) in crossing.iter().enumerate().filter(|(_, crosses)| **crosses) {
            for neighbor in nearby_bins(index, 1, columns, rows) {
                affected[neighbor] = true;
            }
        }
        let mut neighbors = Vec::new();
        let mut local_scores = Vec::new();
        let mut step_scratch = StepFitScratch::default();
        let mut step_neighbors = Vec::new();
        let mut matching = Vec::new();
        let mut steps = Vec::new();
        orientation.filters = evidence
            .iter()
            .enumerate()
            .map(|(index, e)| {
                if hidden.as_ref().is_some_and(|cells| cells[index]) {
                    return Filter::Across;
                }
                let dense = dense_buffer[index];
                if !dense && let Some(surface) = wall_surface[index] {
                    return surface.filter();
                }
                if e.count == 0 || !(affected[index] || dense) {
                    return Filter::Keep;
                }
                let (u, v) = (index % columns, index / columns);
                let centre = P2((u as f64 + 0.5) * pitch.0, (v as f64 + 0.5) * pitch.1);
                // Compare prospective anchors with the smoother part of this
                // neighborhood, so a mixed bin cannot pull the reference plane
                // onto the crossing and inflate its acceptance tolerance.
                let eligible = |i: usize| !dense || evidence[i].count >= MIN_WALL_ANCHOR_RETURNS;
                local_scores.clear();
                local_scores.extend(
                    nearby_bins(index, SUPPORT_RADII[SUPPORT_RADII.len() - 1], columns, rows)
                        .filter(|&i| eligible(i))
                        .filter_map(|i| roughness[i]),
                );
                local_scores.sort_unstable_by(f64::total_cmp);
                let noise = local_scores.get(local_scores.len() / 4).copied().unwrap_or(f64::INFINITY);
                let max_roughness = 2.0 * noise + 3.0;
                if !dense && !crossing[index] && roughness[index].is_some_and(|score| score <= max_roughness) {
                    return Filter::Keep;
                }
                let noisy_nearby =
                    dense && nearby_bins(index, 2, columns, rows).any(|i| matches!(detected[i], Some(Crossing::NoisyOblique(_))));
                let radii: &[usize] = if noisy_nearby {
                    &DENSE_SUPPORT_RADII[1..]
                } else if dense {
                    &DENSE_SUPPORT_RADII
                } else {
                    &SUPPORT_RADII
                };
                for &radius in radii {
                    neighbors.clear();
                    neighbors.extend(
                        nearby_bins(index, radius, columns, rows)
                            .filter(|&i| eligible(i))
                            .filter(|&i| roughness[i].is_some_and(|score| score <= max_roughness))
                            .map(|i| &evidence[i]),
                    );
                    if neighbors.len() >= 3 {
                        break;
                    }
                }
                if dense && !projecting[index] && max_roughness.is_finite() && e.count >= MIN_DENSE_RETURNS {
                    // A clean cell beside a step can be buffered with its mixed
                    // neighbor. Use only independently matching wall anchors.
                    if !crossing[index] && e.connected_footprint() && e.wall_roughness() <= max_roughness {
                        let local = Surface::new(e, e.measured_slope());
                        matching.clear();
                        matching.extend(
                            nearby_bins(index, 4, columns, rows)
                                .filter(|&i| eligible(i) && roughness[i].is_some_and(|score| score <= max_roughness))
                                .filter_map(|i| {
                                    let anchor = &evidence[i];
                                    let surface = Surface::new(anchor, anchor.measured_slope());
                                    (local.continues(&surface, local.centre) && local.continues(&surface, surface.centre)).then_some(anchor)
                                }),
                        );
                        if matching.len() >= 3 {
                            return Filter::supported(centre, pitch, &matching);
                        }
                    }
                    // Pure samples on both sides can corroborate a measured
                    // step even if overlap evidence buffered their cells.
                    step_neighbors.clear();
                    step_neighbors.extend(
                        nearby_bins(index, 3, columns, rows).filter(|&i| !projecting[i] && detected[i].is_none()).filter_map(|i| {
                            let anchor = &evidence[i];
                            (anchor.count >= MIN_DENSE_RETURNS && anchor.connected_footprint() && anchor.wall_roughness() <= max_roughness)
                                .then_some(anchor)
                        }),
                    );
                    if let Some(step) =
                        orientation.fit_wall_step(index, &evidence, &step_neighbors, &mut step_scratch, max_roughness, band_width)
                    {
                        let result = Filter::Step(steps.len());
                        steps.push(step);
                        return result;
                    }
                }
                if neighbors.is_empty() && !crossing[index] && !dense { Filter::Keep } else { Filter::supported(centre, pitch, &neighbors) }
            })
            .collect();
        orientation.steps = steps;
        orientation
    }

    pub(super) fn accepts(&self, at: P2, offset: f64) -> bool {
        let (u, v) = self.cell(at);
        self.filters[v * self.columns + u].accepts(at, offset, &self.steps)
    }
}
