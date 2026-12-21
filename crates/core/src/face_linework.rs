//! Curves drawn in a host face's own coordinates, with a stroke and an optional fill.

use serde::{Deserialize, Serialize};

use crate::curves::Curve;
use crate::face::{Chart, FaceId};
use crate::geom::{self, P2, Region};
use crate::graphics::Detail;
use crate::model::{Guid, MAX_COORD, MAX_POINTS, MAX_TEXT, Model, TOL};
use crate::sketch::{self, SketchLine};

mod dxf;
pub use dxf::DxfPlacement;

#[cfg(test)]
mod record_errors;
#[cfg(test)]
mod tests;

/// Total across all curves in one drawing. Each curve still uses the model's per-curve limit.
/// Limit the curve count independently so a drawing can enter the sketch solver.
pub const MAX_CURVE_POINTS: usize = 65_536;
pub const MAX_CURVES: usize = sketch::MAX_LINES;

/// The total number of chart-space points a set of curves can be drawn with.
pub const MAX_DRAWN_POINTS: usize = 98_304;
/// The most turns resolved for one segment on a periodic face.
const MAX_TURNS: f64 = 64.0;
/// Bound the paths handed to the renderer when clipping multiplies the number of segments.
const MAX_CLIPPED_POINTS: usize = 131_072;
pub(crate) const EPS: f64 = 1e-6;

/// A set of strokes on one face, optionally forming one filled boundary with holes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceLinework {
    pub host: Guid,
    pub face: FaceId,
    #[serde(with = "curves")]
    pub curves: Vec<Curve>,
    pub style: String,
    #[serde(default)]
    pub fill: Option<String>,
    #[serde(default = "coarse")]
    pub detail: Detail,
}

const fn coarse() -> Detail {
    Detail::Coarse
}

/// Curves use the same flat fields as individual detail and sketch lines.
mod curves {
    use std::fmt;

    use serde::de::{Error, SeqAccess, Visitor};
    use serde::{Deserializer, Serializer, ser::SerializeSeq};

    use super::{Curve, MAX_COORD, MAX_CURVE_POINTS, MAX_CURVES, MAX_POINTS};
    use crate::curves::Fields;

    pub(super) fn serialize<S: Serializer>(curves: &[Curve], serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(curves.len()))?;
        for curve in curves {
            seq.serialize_element(&Fields::of(curve))?;
        }
        seq.end()
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Curve>, D::Error> {
        deserializer.deserialize_seq(Curves)
    }

    struct Curves;

    impl<'de> Visitor<'de> for Curves {
        type Value = Vec<Curve>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "a list of curves with up to {MAX_CURVE_POINTS} curve points in all")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let too_many = || A::Error::custom(format!("up to {MAX_CURVES} curves in all"));
            if seq.size_hint().is_some_and(|len| len > MAX_CURVES) {
                return Err(too_many());
            }
            let mut curves = Vec::new();
            let mut count: usize = 0;
            while let Some(fields) = seq.next_element::<Fields>()? {
                let size = [
                    fields.start.zip(fields.end).map(|_| 2),
                    fields.points.as_ref().map(Vec::len),
                    fields.arcs.as_ref().map(Vec::len),
                    fields.control.as_ref().map(Vec::len),
                    fields.knots.as_ref().map(Vec::len),
                    fields.fit.as_ref().map(Vec::len),
                ]
                .into_iter()
                .flatten()
                .max()
                .unwrap_or(1)
                .max(1);
                count = count.saturating_add(size);
                if curves.len() >= MAX_CURVES {
                    return Err(too_many());
                }
                if size > MAX_POINTS {
                    return Err(A::Error::custom(format!("up to {MAX_POINTS} points per curve")));
                }
                if count > MAX_CURVE_POINTS {
                    return Err(A::Error::custom(format!("up to {MAX_CURVE_POINTS} curve points in all")));
                }
                if fields.through.is_some_and(|q| !q.is_finite() || q.0.abs().max(q.1.abs()) > MAX_COORD) {
                    return Err(A::Error::custom(format!("an arc's through point must be within {MAX_COORD} mm")));
                }
                curves.push(fields.curve().map_err(A::Error::custom)?);
            }
            Ok(curves)
        }
    }
}

/// Read the same list of curves from a command as from a project file.
pub(crate) fn read_curves(value: &serde_json::Value) -> Result<Vec<Curve>, serde_json::Error> {
    curves::deserialize(value)
}

impl FaceLinework {
    /// A filled set's boundary and holes, resolved by the sketch solver.
    pub fn region(&self) -> Option<Region> {
        self.fill.as_ref()?;
        self.solve().ok()
    }

    fn lines(&self) -> Vec<SketchLine> {
        self.curves.iter().cloned().map(Into::into).collect()
    }

    fn solve(&self) -> Result<Region, String> {
        let lines = self.lines();
        sketch::solve_one(&lines).map_err(|why| sketch::say(&why, &sketch::namer(&lines)))
    }

    /// Use the same stored station as a survey item, but construct circles, hatches and
    /// line patterns in millimetres on the developed surface. Other hosts need no copy.
    pub(crate) fn developed(&self, m: &Model) -> Option<(Chart, std::borrow::Cow<'_, Self>)> {
        let chart = m.face_chart(self.host, self.face)?;
        let curves = self.at_scale(chart.station_scale());
        Some((chart.developed(), curves))
    }

    pub(crate) fn at_scale(&self, k: f64) -> std::borrow::Cow<'_, Self> {
        if k == 1.0 {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut a = self.clone();
        a.map(|p| P2(p.0 * k, p.1));
        std::borrow::Cow::Owned(a)
    }

    /// The independent items enclosed by the strokes, whether filled or unfilled. Solve on the
    /// developed surface so arc radii are physical lengths, then return to stored face stations.
    pub(crate) fn item_regions(&self, m: &Model) -> Result<Vec<Region>, String> {
        let chart = m.face_chart(self.host, self.face).ok_or("the drawing's host face is missing")?;
        let k = chart.station_scale();
        let lines = self.at_scale(k).lines();
        let mut profile = sketch::solve_lines(&lines, Some(k)).map_err(|why| {
            // Overlapping copies also produce branches at their welded vertices. Use the
            // solver's first diagnostic, which ranks the overlap ahead of those branches.
            let guidance = match why.first() {
                Some(sketch::Problem::Cross { .. } | sketch::Problem::Branch { .. }) => {
                    "This tool cannot record shared joint networks yet. "
                }
                _ => "",
            };
            let detail = sketch::say(&why, &sketch::namer(&lines));
            format!("Use separate closed loops with optional holes. {guidance}{detail}")
        })?;
        for r in &mut profile.regions {
            for p in r.outer.iter_mut().chain(r.holes.iter_mut().flatten()) {
                p.0 /= k;
            }
        }
        Ok(profile.regions)
    }

    /// Whether any stroke or filled area extends beyond the available face, including its openings.
    pub fn outside(&self, m: &Model) -> bool {
        self.developed(m).is_none_or(|(chart, a)| a.outside_on(&chart))
    }

    /// The off-face warning on a face chart already obtained from the model.
    pub(crate) fn outside_on(&self, chart: &Chart) -> bool {
        let rect = FaceRect::new(chart);
        let outside_stroke = self.curves.iter().any(|curve| {
            let points = curve.points();
            if rect.is_some_and(|r| r.contains(&points)) {
                return false;
            }
            points.windows(2).any(|w| {
                let a = w[0];
                let b = w[1];
                let length = a.dist(b);
                let kept: f64 = clip_segment(chart, [a, b]).iter().map(|[a, b]| a.dist(*b)).sum();
                length - kept > EPS.max(length * 1e-12)
            })
        });
        outside_stroke
            || self.region().is_some_and(|region| {
                let measured = chart.measure(&region.outer, &region.holes);
                let tol = (region.area().abs() * 1e-9).max(0.01);
                measured.outside > tol || measured.cut > 0.01
            })
    }

    /// Stroke paths in chart coordinates, clipped to the face and wrapped to its principal turn. Paths split at openings,
    /// the chart seam, and any interval outside the face.
    pub fn clipped_paths(&self, chart: &Chart) -> Vec<Vec<P2>> {
        self.clipped_strokes(chart).0
    }

    /// Also tell the renderer whether clipping ran out of room for another visible segment.
    pub(crate) fn clipped_strokes(&self, chart: &Chart) -> (Vec<Vec<P2>>, bool) {
        self.clip_to_limit(chart, MAX_CLIPPED_POINTS)
    }

    fn clip_to_limit(&self, chart: &Chart, limit: usize) -> (Vec<Vec<P2>>, bool) {
        let mut paths: Vec<Vec<P2>> = Vec::new();
        let mut incomplete = false;
        let rect = FaceRect::new(chart);
        let mut count = 0;
        for curve in &self.curves {
            let points = curve.points();
            if rect.is_some_and(|r| r.contains(&points))
                && points.len() >= 2
                && count + points.len() <= limit
                && points.windows(2).all(|p| p[0].dist(p[1]) > EPS)
            {
                count += points.len();
                paths.push(points);
                continue;
            }
            let mut can_join = false;
            for w in points.windows(2) {
                let Some(parts) = clip_bounded(chart, [w[0], w[1]]) else {
                    incomplete = true;
                    can_join = false;
                    continue;
                };
                if parts.is_empty() {
                    can_join = false;
                }
                for [a, b] in parts {
                    if can_join
                        && let Some(path) = paths.last_mut()
                        && path.last().is_some_and(|end| end.dist(a) <= EPS)
                    {
                        if count == limit {
                            return (paths, true);
                        }
                        path.push(b);
                        count += 1;
                    } else {
                        if count + 2 > limit {
                            return (paths, true);
                        }
                        paths.push(vec![a, b]);
                        count += 2;
                    }
                    can_join = true;
                }
            }
        }
        (paths, incomplete)
    }

    /// Take all curves by a rigid map in their chart, including the handedness of arcs and tangents.
    pub(crate) fn map(&mut self, f: impl Fn(P2) -> P2) {
        self.curves.iter_mut().for_each(|c| *c = c.map(&f));
    }
}

/// A rectangular chart without seams or openings. A stroke or triangle wholly inside
/// this convex boundary needs no per-edge clipping, even on a developed arc wall.
#[derive(Clone, Copy)]
pub(crate) struct FaceRect(P2, P2);

impl FaceRect {
    pub(crate) fn new(chart: &Chart) -> Option<Self> {
        if !chart.openings.is_empty() || chart.period().is_some() || chart.facet_index.is_some() {
            return None;
        }
        let [ring] = chart.outline.as_slice() else { return None };
        let [a, b, c, d] = match ring.as_slice() {
            &[a, b, c, d] => [a, b, c, d],
            // A curved wall samples both edges at each chord station. On the developed
            // face those are still straight edges if their heights are exactly constant.
            samples if samples.len() > 4 && samples.len().is_multiple_of(2) => {
                let (bottom, top) = samples.split_at(samples.len() / 2);
                let (a, b, c, d) = (*bottom.first()?, *bottom.last()?, *top.first()?, *top.last()?);
                if !bottom.windows(2).all(|p| p[0].0 < p[1].0)
                    || !bottom.iter().zip(top.iter().rev()).all(|(p, q)| p.0 == q.0 && p.1 == a.1 && q.1 == c.1)
                {
                    return None;
                }
                [a, b, c, d]
            }
            _ => return None,
        };
        if a.0 == c.0
            || a.1 == c.1
            || !((a.0 == b.0 && b.1 == c.1 && c.0 == d.0 && d.1 == a.1) || (a.1 == b.1 && b.0 == c.0 && c.1 == d.1 && d.0 == a.0))
        {
            return None;
        }
        Some(Self(P2(a.0.min(c.0), a.1.min(c.1)), P2(a.0.max(c.0), a.1.max(c.1))))
    }

    pub(crate) fn contains(self, points: &[P2]) -> bool {
        let Self(lo, hi) = self;
        points.iter().all(|p| p.0 > lo.0 + EPS && p.1 > lo.1 + EPS && p.0 < hi.0 - EPS && p.1 < hi.1 - EPS)
    }
}

/// Clip a chord to the union of the face's outlines, less the interiors of its openings.
/// The returned chords follow its original direction, split and wrapped at seams of a periodic face.
pub(crate) fn clip_segment(chart: &Chart, chord: [P2; 2]) -> Vec<[P2; 2]> {
    clip_bounded(chart, chord).unwrap_or_default()
}

fn clip_bounded(chart: &Chart, [a, b]: [P2; 2]) -> Option<Vec<[P2; 2]>> {
    let Some(period) = chart.period().filter(|p| *p > EPS) else { return Some(clip_turn(chart, a, b)) };
    let first = (a.0.min(b.0) / period).floor();
    let last = (a.0.max(b.0) / period).ceil().max(first + 1.0) - 1.0;
    if !(first.is_finite() && last.is_finite()) || last - first >= MAX_TURNS {
        return None;
    }
    Some(
        (0..=((last - first) as usize))
            .flat_map(|i| {
                let turn = if a.0 <= b.0 { first + i as f64 } else { last - i as f64 };
                let shift = P2(turn * period, 0.0);
                clip_turn(chart, a - shift, b - shift)
            })
            .collect(),
    )
}

fn clip_turn(chart: &Chart, a: P2, b: P2) -> Vec<[P2; 2]> {
    let length = a.dist(b);
    if !length.is_finite() || length <= EPS {
        return Vec::new();
    }
    let direction = (b - a) * (1.0 / length);
    let inside = union(chart.outline.iter().flat_map(|ring| ring_spans(a, direction, length, ring, true)).collect());
    let cut = union(chart.openings.iter().flat_map(|ring| ring_spans(a, direction, length, ring, false)).collect());
    difference(inside, &cut).into_iter().map(|[s, t]| [a + direction * s, a + direction * t]).collect()
}

type Span = [f64; 2];

/// Each intersection of a ring with the line toggles its interior. Intersections at vertices follow the half-open rule,
/// and any collinear spans are treated separately so strokes can lie along the rim of a hole.
fn ring_spans(a: P2, u: P2, length: f64, ring: &[P2], include_boundary: bool) -> Vec<Span> {
    let mut crossings = Vec::new();
    let mut boundary = Vec::new();
    let signed = |p: P2| {
        let h = u.cross(p);
        if h.abs() <= EPS { 0.0 } else { h }
    };
    for (p, q) in geom::ring_edges(ring) {
        let (p, q) = (p - a, q - a);
        let (h, k) = (signed(p), signed(q));
        if (h > 0.0) != (k > 0.0) {
            crossings.push(u.dot(p + (q - p) * (h / (h - k))));
        }
        if h == 0.0 && k == 0.0 {
            let (s, t) = (u.dot(p), u.dot(q));
            boundary.push([s.min(t), s.max(t)]);
        }
    }
    let trim = |s: f64, t: f64| {
        let (s, t) = (s.max(0.0), t.min(length));
        (t - s > EPS).then_some([s, t])
    };
    crossings.sort_by(f64::total_cmp);
    let mut inside: Vec<_> = crossings.as_chunks::<2>().0.iter().filter_map(|&[a, b]| trim(a, b)).collect();
    let boundary: Vec<_> = boundary.into_iter().filter_map(|[s, t]| trim(s, t)).collect();
    if include_boundary {
        inside.extend(boundary);
        inside
    } else {
        difference(inside, &union(boundary))
    }
}

fn union(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
    let mut merged: Vec<Span> = Vec::new();
    for span in spans {
        if let Some(last) = merged.last_mut()
            && span[0] <= last[1] + EPS
        {
            last[1] = last[1].max(span[1]);
        } else {
            merged.push(span);
        }
    }
    merged
}

fn difference(inside: Vec<Span>, cut: &[Span]) -> Vec<Span> {
    let mut out = Vec::new();
    let mut cutter = 0;
    for [mut a, b] in inside {
        while let Some(&[s, t]) = cut.get(cutter).filter(|span| span[0] < b) {
            if s - a > EPS {
                out.push([a, s]);
            }
            a = a.max(t);
            if a >= b {
                break;
            }
            cutter += 1;
        }
        if b - a > EPS {
            out.push([a, b]);
        }
    }
    out
}

/// Validate references and the curve budgets before tessellating any strokes or solving a filled boundary.
pub(crate) fn check(m: &Model, who: &str, a: &FaceLinework) -> Result<(), String> {
    let Some(host) = m.elements.get(a.host) else {
        return Err(format!("{who}: its host {} is missing", m.shown(a.host)));
    };
    if !a.face.of(host.category()) {
        return Err(format!("{who}: a {} has no {} face", host.category(), a.face.name()));
    }
    let check_name = |name: &str, what: &str, exists: bool| {
        if name.trim().is_empty() || name.chars().take(MAX_TEXT + 1).count() > MAX_TEXT || name.chars().any(char::is_control) {
            Err(format!("{who}: its {what} is a name of up to {MAX_TEXT} characters"))
        } else if !exists {
            Err(format!("{who}: the project has no {what} named `{name}`"))
        } else {
            Ok(())
        }
    };
    check_name(&a.style, "line style", m.line_styles.contains_key(&a.style))?;
    if let Some(name) = &a.fill {
        check_name(name, "fill pattern", m.fill_patterns.contains_key(name))?;
    }
    check_curves(who, &a.curves)?;
    if a.fill.is_some() {
        let developed =
            if matches!(host, crate::model::Element::Wall(w) if w.arc != 0.0) { a.developed(m).map(|(_, drawing)| drawing) } else { None };
        developed
            .as_deref()
            .unwrap_or(a)
            .solve()
            .map_err(|e| format!("{who}: its filled curves must form one boundary with any holes. {e}"))?;
    }
    Ok(())
}

fn check_curves(who: &str, curves: &[Curve]) -> Result<(), String> {
    if curves.is_empty() {
        return Err(format!("{who}: draw at least one curve"));
    }
    if curves.len() > MAX_CURVES {
        return Err(format!("{who}: up to {MAX_CURVES} curves in all"));
    }
    let count = curves.iter().fold(0usize, |n, c| n.saturating_add(c.count().max(1)));
    if count > MAX_CURVE_POINTS {
        return Err(format!("{who}: up to {MAX_CURVE_POINTS} curve points in all"));
    }
    let mut drawn = 0;
    let mut name = format!("{who} curve ");
    let prefix = name.len();
    for (i, curve) in curves.iter().enumerate() {
        use std::fmt::Write as _;
        name.truncate(prefix);
        let _ = write!(name, "{}", i + 1);
        curve.sound(&name)?;
        drawn += curve.drawn_len();
        if drawn > MAX_DRAWN_POINTS {
            return Err(format!("{who}: up to {MAX_DRAWN_POINTS} drawn points in all"));
        }
    }
    for (i, curve) in curves.iter().enumerate() {
        // sound already checked every straight vertex. A single long edge is
        // sufficient to establish the minimum length, even for an open path.
        if let Curve::Poly { points, arcs, .. } = curve
            && arcs.is_empty()
            && points[0].dist(points[1]) > TOL
        {
            continue;
        }
        let points = curve.points();
        if points.iter().any(|q| !q.is_finite() || q.0.abs().max(q.1.abs()) > MAX_COORD + EPS) {
            return Err(format!("{who} curve {}: it reaches beyond {MAX_COORD} mm", i + 1));
        }
        if points.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>() <= TOL {
            return Err(format!("{who} curve {}: it is {TOL} mm long or less", i + 1));
        }
    }
    Ok(())
}
