//! Sample a placed scan onto one wall face and measure the resulting surface against the scan.

use super::shape::{self, Face, FaceShape, FacetIndex};
use super::shape_points::on_outline;
use super::{Axis, Hole};
use crate::geom::P2;
use crate::model::{Element, Id, MAX_COORD, MAX_SHAPE_POINTS, Model, PointCloud, Shape, ShapePoint, TOL, Wall};

mod orientation;

/// Default spacing between wall face controls, in millimetres.
pub const DEFAULT_SPACING: f64 = 500.0;
/// Default normal distance from the nominal face within which to consider scan points, in millimetres.
pub const DEFAULT_REACH: f64 = 250.0;

pub(crate) struct Options {
    pub spacing: f64,
    pub reach: f64,
    pub smooth: bool,
}

#[derive(Debug)]
pub(crate) struct Fit {
    pub shape: Shape,
    pub matched_points: usize,
    pub covered_cells: usize,
    pub total_cells: usize,
    pub rms_mm: f64,
    pub max_mm: f64,
}

struct GridAxis {
    length: f64,
    intervals: usize,
}

impl GridAxis {
    fn new(length: f64, spacing: f64) -> Self {
        // Rigid transforms round each wall endpoint to the micron. Do not add a grid interval
        // when that rounding increases a spacing-multiple length by less than two microns.
        let desired = ((length - 0.002) / spacing).ceil();
        // Keep the 1 mm matching neighbourhoods of adjacent controls disjoint,
        // including on walls whose dimensions are smaller than the requested spacing.
        let separated = (length / (2.0 * TOL)).ceil() - 1.0;
        Self { length, intervals: desired.min(separated) as usize }
    }

    fn count(&self) -> usize {
        self.intervals + 1
    }

    fn nearest(&self, value: f64) -> usize {
        (value / self.length * self.intervals as f64).round() as usize
    }

    fn point(&self, index: usize) -> f64 {
        if self.intervals == 0 { self.length * 0.5 } else { self.length * (index as f64 / self.intervals as f64) }
    }
}

fn median(offsets: &mut [f64]) -> Option<f64> {
    let count = offsets.len();
    if count == 0 {
        return None;
    }
    let (lower, upper_middle, _) = offsets.select_nth_unstable_by(count / 2, f64::total_cmp);
    if count.is_multiple_of(2) {
        let lower_middle = lower.iter().copied().max_by(f64::total_cmp)?;
        Some((lower_middle + *upper_middle) * 0.5)
    } else {
        Some(*upper_middle)
    }
}

/// Door and window rectangles ordered by station, with the largest end station up to each entry.
/// Point queries skip windows and doors along other parts of the wall.
struct Openings(Vec<(Hole, f64)>);

impl Openings {
    fn new(m: &Model, id: Id, wall: &Wall) -> Self {
        let guid = m.guid(id);
        let mut holes: Vec<_> = m
            .lookup()
            .referrers(&guid)
            .filter_map(|id| {
                let e = m.elements.get(id)?;
                let (Element::Door(o) | Element::Window(o)) = e else { return None };
                if o.host == guid { super::hole(m, wall, e, o) } else { None }
            })
            .collect();
        holes.sort_unstable_by(|a, b| a.s0.total_cmp(&b.s0));
        let mut furthest = f64::NEG_INFINITY;
        Self(
            holes
                .into_iter()
                .map(|h| {
                    furthest = furthest.max(h.s1);
                    (h, furthest)
                })
                .collect(),
        )
    }

    fn contains(&self, station: f64, z: f64) -> bool {
        let end = self.0.partition_point(|(h, _)| h.s0 < station);
        self.0[..end].iter().rev().take_while(|(_, furthest)| station < *furthest).any(|(h, _)| station < h.s1 && z > h.bottom && z < h.top)
    }
}

pub(crate) fn fit(m: &Model, who: &str, wall_id: Id, face: Face, cloud: &PointCloud, options: Options) -> Result<Fit, String> {
    let wall = m.wall(wall_id).ok_or_else(|| format!("{who}: the target must be a wall"))?;
    if let Some(why) = shape::points_error(m, wall, face) {
        return Err(format!("{who}: {why}"));
    }
    let scan = m.clouds.get(&cloud.cloud).ok_or_else(|| format!("{who}: the placed point cloud has no scan data"))?;
    let Options { spacing, reach, smooth } = options;
    if !(spacing.is_finite() && spacing > 2.0 * TOL && spacing <= MAX_COORD) {
        return Err(format!("{who}: grid spacing must be greater than {} mm and at most {MAX_COORD} mm", 2.0 * TOL));
    }
    if !(reach.is_finite() && reach > 0.0 && reach <= MAX_COORD) {
        return Err(format!("{who}: search distance must be positive and at most {MAX_COORD} mm"));
    }
    let [_, _, size, _] = shape::face_outline(m, wall);
    if !(size.is_finite() && size.0 > 0.0 && size.1 > 0.0) {
        return Err(format!("{who}: the wall face needs positive length and height"));
    }
    let (u, v) = (GridAxis::new(size.0, spacing), GridAxis::new(size.1, spacing));
    let total_cells = u.count().saturating_mul(v.count());
    if total_cells > MAX_SHAPE_POINTS {
        return Err(format!("{who}: the grid has {total_cells} cells and can have at most {MAX_SHAPE_POINTS}; increase grid spacing"));
    }

    let place = m.cloud_place(cloud);
    let tangent = Axis::of(wall).tangent(0.0);
    let normal = tangent.perp();
    let (ext, int) = super::faces(m, wall);
    let (nominal, sign) = match face {
        Face::Exterior => (ext, 1.0),
        Face::Interior => (int, -1.0),
    };
    let base = m.own_base(wall);
    let openings = Openings::new(m, wall_id, wall);
    let project = |raw| {
        let [x, y, z] = place(raw);
        let plan = P2(x, y) - wall.start;
        let (station, height) = (plan.dot(tangent), z - base);
        let offset = (plan.dot(normal) - nominal) * sign;
        // Beyond the nominal wall's mid-plane, the scan could be of the opposite face.
        // This leaves both signs available on the selected side.
        if !(offset > (int - ext) * 0.5
            && offset.abs() <= reach
            && (-TOL..=size.0 + TOL).contains(&station)
            && (-TOL..=size.1 + TOL).contains(&height))
            || openings.contains(station, z)
        {
            return None;
        }
        Some((P2(station.clamp(0.0, size.0), height.clamp(0.0, size.1)), offset))
    };
    let orientation = orientation::Orientation::measure(size, scan.points().iter().copied().filter_map(project));
    let eligible = |raw| project(raw).filter(|&(at, offset)| orientation.accepts(at, offset));

    let cells: Vec<_> = (0..total_cells)
        .map(|index| {
            let at = P2(u.point(index % u.count()), v.point(index / u.count()));
            (at, !openings.contains(at.0, base + at.1))
        })
        .collect();
    let cell_offsets = || {
        scan.points().iter().copied().filter_map(|raw| {
            let (P2(s, h), offset) = eligible(raw)?;
            let index = v.nearest(h) * u.count() + u.nearest(s);
            cells[index].1.then_some((index, offset))
        })
    };

    // Count first to pack each cell's offsets into one buffer. The counts become
    // write positions and then the ends of the filled cell slices.
    let mut cell_ends = vec![0; total_cells];
    for (index, _) in cell_offsets() {
        cell_ends[index] += 1;
    }
    let mut count = 0;
    for end in &mut cell_ends {
        let cell_count = *end;
        *end = count;
        count += cell_count;
    }
    let mut offsets = vec![0.0; count];
    for (index, offset) in cell_offsets() {
        let end = &mut cell_ends[index];
        offsets[*end] = offset;
        *end += 1;
    }

    let mut shape = wall.shape.face(face).as_ref().and_then(FaceShape::points).cloned().unwrap_or_default();
    let mut covered_cells = 0;
    let mut start = 0;
    for ((at, _), end) in cells.into_iter().zip(cell_ends) {
        let cell = &mut offsets[start..end];
        start = end;
        let Some(z) = median(cell) else { continue };
        covered_cells += 1;
        if let Some(point) = shape.points.iter_mut().find(|p| on_outline(p.at, size.0, size.1).dist(at) <= TOL) {
            // A project save and reopen can round the stored offset by a few floating-point bits.
            let roundoff = 8.0 * f64::EPSILON * z.abs().max(point.z.abs()).max(1.0);
            if (point.z - z).abs() > roundoff {
                point.z = z;
            }
        } else {
            shape.points.push(ShapePoint { at, z, ..ShapePoint::default() });
        }
    }
    drop(offsets);
    if covered_cells == 0 {
        return Err(format!("{who}: no scan points support controls on the {} face within {}", face.name(), m.with_unit(reach)));
    }

    let mut candidate = wall.clone();
    *candidate.shape.face_mut(face) = Some(FaceShape::from_points(shape.clone(), smooth));
    let [ext_field, int_field] = shape::check_fields(m, who, &candidate)?;
    let field = match face {
        Face::Exterior => ext_field,
        Face::Interior => int_field,
    }
    .ok_or_else(|| format!("{who}: no fitted wall surface"))?;
    // The existing spatial index also serves faceted surfaces, avoiding a scan of all
    // triangles for each cloud point. Use the same planes as the validated wall.
    let faceted_index = field.facet_index().is_none().then(|| FacetIndex::new(&field.facets));
    let mut matched_points = 0;
    let (mut sum_squared, mut max_mm) = (0.0, 0.0_f64);
    for (at, measured) in scan.points().iter().copied().filter_map(eligible) {
        let plane = faceted_index.as_ref().map_or_else(|| field.plane(at), |index| index.plane(&field.facets, size, at));
        let deviation = (measured - plane.at(at)).abs();
        sum_squared += deviation * deviation;
        max_mm = max_mm.max(deviation);
        matched_points += 1;
    }
    let rms_mm = (sum_squared / matched_points as f64).sqrt();
    Ok(Fit { shape, matched_points, covered_cells, total_cells, rms_mm, max_mm })
}

#[cfg(test)]
mod tests;
