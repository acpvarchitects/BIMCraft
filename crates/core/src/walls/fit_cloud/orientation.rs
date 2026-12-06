//! Separate surfaces running across a wall's chart from the wall's own returns.

use crate::geom::P2;

/// Survey evidence uses a physical chart scale, independent of the authored control grid.
const EVIDENCE_PITCH: f64 = 62.5;
/// Coarsen the pitch on very large walls before allocating the evidence grid.
const MAX_EVIDENCE_BINS: usize = 128_000;
/// A resolvable local plane with a steeper gradient is evidence of a crossing surface.
const WALL_SLOPE: f64 = 0.65;
/// Extrapolating the wall beside a crossing requires densely sampled evidence.
const MIN_DENSE_RETURNS: u32 = 25;
/// Several returns can support a wall anchor even beside much denser clutter.
const MIN_WALL_ANCHOR_RETURNS: u32 = 3;
/// A wall attachment must extend across the slope, beyond a clipped sliver.
const WALL_ATTACHMENT_SPREAD: f64 = 4.0;
/// A wider search lets a thick intersection use wall returns beyond its neighboring bins.
const SUPPORT_RADII: [usize; 3] = [1, 2, 4];
/// Search beyond the buffer around a dense oblique junction.
const DENSE_SUPPORT_RADII: [usize; 3] = [2, 4, 8];
/// Tenth-millimetre evidence coordinates leave the fitted measurements themselves unchanged.
const EVIDENCE_SCALE: f64 = 10.0;

#[derive(Default)]
struct Accumulator {
    count: u32,
    sums: [i64; 3],
    products: [i128; 6],
    depth_bands: u64,
    depth_bounds: [i64; 2],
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
        if self.count == 0 {
            self.depth_bounds = [coords[2]; 2];
        }
        self.depth_bounds[0] = self.depth_bounds[0].min(coords[2]);
        self.depth_bounds[1] = self.depth_bounds[1].max(coords[2]);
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
}

#[derive(Clone, Copy)]
enum Crossing {
    Perpendicular,
    Oblique(P2),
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
            if slope.length() > WALL_SLOPE && normal - explained < 0.12 * explained {
                return Some(Crossing::Oblique(slope));
            }
        }
        perpendicular.then_some(Crossing::Perpendicular)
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

    fn wall_slope(&self) -> P2 {
        let [u, v, _] = self.squares;
        let [uv, un, vn] = self.cross;
        let ridge = 0.001 * (u + v).max(1.0);
        let (u, v) = (u + ridge, v + ridge);
        let det = u * v - uv * uv;
        let slope = P2((un * v - vn * uv) / det, (vn * u - un * uv) / det);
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

    fn joins_wall(&self, wall: &Self, at: P2) -> bool {
        // A mixed steep bin cannot widen the tolerance of independent wall evidence.
        self.depth_gap(wall, at) <= (3.0 * wall.variance.sqrt()).max(4.0)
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

impl Orientation {
    fn nearby(&self, index: usize, radius: usize) -> impl Iterator<Item = usize> {
        nearby_bins(index, radius, self.columns, self.rows)
    }

    fn shared_boundary(&self, i: usize, j: usize) -> P2 {
        let u = (i % self.columns + j % self.columns + 1) as f64 * 0.5 * self.pitch.0;
        let v = (i / self.columns + j / self.columns + 1) as f64 * 0.5 * self.pitch.1;
        P2(u, v)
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

    fn dense_crossing_buffers(
        &self,
        evidence: &[Evidence],
        detected: &[Option<Crossing>],
        crossing: &[bool],
        band_width: f64,
    ) -> (Vec<bool>, Vec<bool>) {
        let mut buffer = vec![false; evidence.len()];
        let mut stays_on_wall = vec![false; evidence.len()];
        let steep: Vec<_> = detected
            .iter()
            .enumerate()
            .map(|(i, detection)| match *detection {
                Some(Crossing::Oblique(slope)) if crossing[i] && evidence[i].count >= MIN_DENSE_RETURNS => {
                    Some(Surface::new(&evidence[i], slope))
                }
                _ => None,
            })
            .collect();
        if steep.iter().all(Option::is_none) {
            return (buffer, stays_on_wall);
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
            .map(|(i, e)| (e.count >= MIN_WALL_ANCHOR_RETURNS && detected[i].is_none()).then(|| Surface::new(e, e.wall_slope())))
            .collect();
        let wall_supported = self.independently_supported_wall(&wall, &near_steep, &buffer);
        let mut visited = vec![false; evidence.len()];
        let mut component = Vec::new();
        for start in 0..evidence.len() {
            if visited[start] || steep[start].is_none() {
                continue;
            }
            component.clear();
            component.push(start);
            visited[start] = true;
            let mut cursor = 0;
            let mut attachments = WallAttachments::default();
            let mut continues_wall = false;
            // Steep cells form a patch only if their measured planes meet.
            // Retain a continuous bend or ramp with wall attachments on
            // opposing sides. A clipped junction generally has one or none.
            while let Some(&i) = component.get(cursor) {
                cursor += 1;
                let Some(surface) = &steep[i] else { continue };
                let axis = surface.slope.unit();
                for j in self.nearby(i, 1) {
                    let boundary = self.shared_boundary(i, j);
                    if let Some(other) = &steep[j] {
                        if !visited[j] && surface.continues(other, boundary) {
                            visited[j] = true;
                            component.push(j);
                        }
                    } else if wall_supported[j] && !continues_wall {
                        let Some(anchor) = &wall[j] else { continue };
                        let side = (anchor.centre - surface.centre).dot(axis);
                        if side.abs() > 0.25 * self.pitch.0.min(self.pitch.1)
                            && evidence[j].spread_along(axis) > WALL_ATTACHMENT_SPREAD
                            && surface.joins_wall(anchor, boundary)
                        {
                            continues_wall = attachments.add(axis * side.signum());
                        }
                    }
                }
            }
            for &i in &component {
                if continues_wall {
                    stays_on_wall[i] = true;
                } else {
                    for j in self.nearby(i, 1) {
                        buffer[j] = true;
                    }
                }
            }
        }
        (buffer, stays_on_wall)
    }

    fn cell(&self, P2(u, v): P2) -> (usize, usize) {
        let (u, v) = ((u / self.pitch.0) as usize, (v / self.pitch.1) as usize);
        (u.min(self.columns - 1), v.min(self.rows - 1))
    }

    pub(super) fn measure(size: P2, points: impl Iterator<Item = (P2, f64)>) -> Self {
        let (columns, rows) = grid_size(size);
        let pitch = P2(size.0 / columns as f64, size.1 / rows as f64);
        let mut orientation = Self { columns, rows, pitch, filters: Vec::new() };
        let mut accumulators: Vec<_> = (0..columns * rows).map(|_| Accumulator::default()).collect();
        let band_width = (0.2 * pitch.0.min(pitch.1)).clamp(5.0, 15.0);
        for (at, offset) in points {
            let (u, v) = orientation.cell(at);
            accumulators[v * columns + u].observe(at, offset, band_width);
        }

        let evidence: Vec<_> = accumulators.into_iter().map(Accumulator::finish).collect();
        let detected: Vec<_> = evidence.iter().map(Evidence::crossing).collect();
        let crossing: Vec<_> = evidence.iter().zip(&detected).map(|(e, c)| c.is_some() && e.lateral_support()).collect();
        let (dense_buffer, stays_on_wall) = orientation.dense_crossing_buffers(&evidence, &detected, &crossing, band_width);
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
        orientation.filters = evidence
            .iter()
            .enumerate()
            .map(|(index, e)| {
                if e.count == 0 || !(affected[index] || dense_buffer[index]) || (stays_on_wall[index] && !dense_buffer[index]) {
                    return Filter::Keep;
                }
                let (u, v) = (index % columns, index / columns);
                let centre = P2((u as f64 + 0.5) * pitch.0, (v as f64 + 0.5) * pitch.1);
                // Compare prospective anchors with the smoother part of this
                // neighborhood, so a mixed bin cannot pull the reference plane
                // onto the crossing and inflate its acceptance tolerance.
                let dense = dense_buffer[index];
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
                if !crossing[index] && roughness[index].is_some_and(|score| score <= max_roughness) {
                    return Filter::Keep;
                }
                let radii = if dense { DENSE_SUPPORT_RADII } else { SUPPORT_RADII };
                for radius in radii {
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
                if neighbors.is_empty() && !crossing[index] && !dense { Filter::Keep } else { Filter::supported(centre, pitch, &neighbors) }
            })
            .collect();
        orientation
    }

    pub(super) fn accepts(&self, at: P2, offset: f64) -> bool {
        let (u, v) = self.cell(at);
        self.filters[v * self.columns + u].accepts(at, offset)
    }
}
