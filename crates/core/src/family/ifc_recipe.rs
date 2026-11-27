//! The editable curves and sweeps that IFC can carry directly, evaluated in family coordinates.
use super::{Family, Frame, forms::FormKind, number, sketch::chorded};
use crate::{
    curves::Curve,
    geom::P2,
    model::Component,
    view3d::{P3, add, cross, dot, mul, sub},
};
use std::collections::HashMap;

pub(crate) struct Sweep {
    pub frame: Frame,
    pub profiles: Vec<Profile>,
    pub void: bool,
    pub kind: SweepKind,
}

pub(crate) enum SweepKind {
    Extrude(f64),
    Revolve { axis: [P2; 2], angle: f64 },
}

pub(crate) struct Profile {
    pub outer: Vec<Curve>,
    pub holes: Vec<Vec<Curve>>,
}

fn key(p: P2) -> [u64; 2] {
    [(p.0 + 0.).to_bits(), (p.1 + 0.).to_bits()]
}

/// Keep the sketch solver's regions, holes and winding. Every directed chord in a ring must be
/// accounted for by the original analytic curve. An ambiguous or snapped boundary keeps its mesh.
fn profiles<'a>(form: &'a super::Form, mut num: impl FnMut(&'a super::Expr) -> Result<f64, String>) -> Option<Vec<Profile>> {
    let regions = form.loops(&mut |e| num(e)).ok()?;
    let rings: Vec<_> = super::rings(&regions).collect();
    let mut edges = HashMap::new();
    let mut ordered = Vec::with_capacity(rings.len());
    for (i, ring) in rings.iter().enumerate() {
        ordered.push(Vec::new());
        for (j, (a, b)) in crate::geom::ring_edges(ring).enumerate() {
            if edges.insert((key(a), key(b)), (i, j)).is_some() {
                return None;
            }
        }
    }
    for line in form.boundary() {
        let exact = line.curve(&mut |e| num(e)).ok()?;
        if !matches!(exact.curve, Curve::Circle { .. } | Curve::Poly { .. }) {
            return None;
        }
        let Curve::Poly { points, closed, .. } = chorded(&exact).curve else { return None };
        let n = points.len().checked_sub(usize::from(!closed))?;
        if n == 0 {
            return None;
        }
        let edge = |j: usize| (key(points[j]), key(points[(j + 1) % points.len()]));
        let (a, b) = edge(0);
        let reversed = !edges.contains_key(&(a, b));
        let mut first = None;
        for k in 0..n {
            let (a, b) = edge(if reversed { n - 1 - k } else { k });
            let (i, j) = edges.remove(&if reversed { (b, a) } else { (a, b) })?;
            let (ring, start) = *first.get_or_insert((i, j));
            if i != ring || j != (start + k) % rings[ring].len() {
                return None;
            }
        }
        let (i, j) = first?;
        ordered[i].push((j, if reversed { exact.curve.reversed() } else { exact.curve }));
    }
    if !edges.is_empty() {
        return None;
    }
    let mut loops = ordered.into_iter().map(|mut curves| {
        curves.sort_by_key(|(j, _)| *j);
        curves.into_iter().map(|(_, curve)| curve).collect()
    });
    regions.into_iter().map(|r| Some(Profile { outer: loops.next()?, holes: loops.by_ref().take(r.holes.len()).collect() })).collect()
}

fn turn(v: P3, axis: P3, angle: f64) -> P3 {
    let (s, c) = angle.sin_cos();
    add(add(mul(v, c), mul(cross(axis, v), s)), mul(axis, dot(v, axis) * (1. - c)))
}

impl Family {
    pub(crate) fn ifc_sweeps(&self, c: &Component) -> Option<Vec<Sweep>> {
        // A sweep item carries one style and cuts by authored form order. Other relationships and
        // individual painted faces keep the evaluated mesh. Nested product bodies are written separately.
        if c.mirrored
            || self.adaptive.is_some()
            || !self.nested_instances.is_empty()
            || super::cutting::has_explicit(&self.forms)
            || self.forms.iter().any(|f| !f.paint.is_empty())
            || !c.face_paint.is_empty()
            || c.params.get(crate::paint::KEY).and_then(|p| p.get("all")).is_some()
        {
            return None;
        }
        let values = self.values(&c.type_name, &c.params).ok()?;
        let family = self.flexed(&values).ok()?;
        let mut read = HashMap::new();
        let mut out = Vec::new();
        for form in &family.forms {
            let mut num = |e| number(e, &values, &mut read).ok();
            if form.visible.as_ref().is_some_and(|v| num(v) == Some(0.)) || (form.void && !form.cuts().forms()) {
                continue;
            }
            if !form.mesh.is_empty() || !matches!(form.kind(), FormKind::Extrusion | FormKind::Revolve) {
                return None;
            }
            let mut frame = family.frame(&form.host).ok()?;
            if !frame.right_handed() {
                return None;
            }
            let (from, to) = (num(&form.from)?, num(&form.to)?);
            let kind = if let Some([p, q]) = form.axis_ends() {
                let (p, q) = (P2(num(&p[0])?, num(&p[1])?), P2(num(&q[0])?, num(&q[1])?));
                let axis = frame.dir((q - p).unit());
                let center = frame.point(p, 0.);
                // Starting a partial turn at its middle lets IFC readers revolve two equal halves
                // about opposite axes, whichever convention they use for a positive angle.
                let rotation = if to - from < 360. { (from + to) * 0.5 } else { from }.to_radians();
                frame.origin = add(center, turn(sub(frame.origin, center), axis, rotation));
                frame.x = turn(frame.x, axis, rotation);
                frame.y = turn(frame.y, axis, rotation);
                frame.z = turn(frame.z, axis, rotation);
                SweepKind::Revolve { axis: [p, q], angle: (to - from).to_radians() }
            } else {
                frame.origin = frame.point(P2(0., 0.), from);
                SweepKind::Extrude(to - from)
            };
            let profiles = profiles(form, |e| number(e, &values, &mut read))?;
            out.push(Sweep { frame, profiles, kind, void: form.void });
        }
        // The reader limits nested representations. Keep larger Boolean trees on the proven mesh path.
        let cutters: usize = out.iter().filter(|s| s.void).map(|s| s.profiles.len()).sum();
        let solids: usize = out.iter().filter(|s| !s.void).map(|s| s.profiles.len()).sum();
        (cutters <= 6 && cutters.saturating_mul(solids) <= 1024).then_some(out)
    }
}
