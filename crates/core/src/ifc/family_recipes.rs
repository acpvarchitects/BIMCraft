//! IFC4 swept solids use the original profile in its own work plane.
use super::{Step, ratio, real, refs};
use crate::{
    curves::Curve,
    family::ifc_recipe::{Profile, Sweep, SweepKind},
    geom::P2,
};

impl Step {
    fn recipe_circle(&mut self, centre: P2, radius: f64) -> u64 {
        let centre = self.point(centre);
        let at = self.add(format!("IFCAXIS2PLACEMENT2D(#{centre},$)"));
        self.add(format!("IFCCIRCLE(#{at},{})", real(radius)))
    }

    fn recipe_loop(&mut self, curves: &[Curve]) -> u64 {
        if let [Curve::Circle { centre, radius }] = curves {
            return self.recipe_circle(*centre, *radius);
        }
        if curves.iter().all(|c| matches!(c, Curve::Poly {arcs, points, closed: false} if arcs.is_empty() && points.len() == 2)) {
            return self.polyline(&curves.iter().map(Curve::start).collect::<Vec<_>>());
        }
        let mut segments = Vec::new();
        for curve in curves {
            for segment in curve.segments() {
                let a = self.point(segment.start);
                let b = self.point(segment.end);
                let item = if let Some((c, r, _, sweep)) = segment.arc() {
                    let circle = self.recipe_circle(c, r);
                    let sense = if sweep > 0.0 { ".T." } else { ".F." };
                    self.add(format!("IFCTRIMMEDCURVE(#{circle},(#{a}),(#{b}),{sense},.CARTESIAN.)"))
                } else {
                    self.add(format!("IFCPOLYLINE((#{a},#{b}))"))
                };
                segments.push(self.add(format!("IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#{item})")));
            }
        }
        self.add(format!("IFCCOMPOSITECURVE(({}),.F.)", refs(&segments)))
    }

    fn recipe_profile(&mut self, p: &Profile) -> u64 {
        let outer = self.recipe_loop(&p.outer);
        if p.holes.is_empty() {
            return self.add(format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{outer})"));
        }
        let holes: Vec<_> = p.holes.iter().map(|c| self.recipe_loop(c)).collect();
        self.add(format!("IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#{outer},({}))", refs(&holes)))
    }

    /// A void applies to every earlier body. A CSG solid and an uncut swept solid can share
    /// the same SolidModel representation, and each final item carries its own form's style.
    pub(super) fn family_items(&mut self, sweeps: &[Sweep]) -> (&'static str, Vec<Vec<u64>>) {
        let mut forms: Vec<Vec<u64>> = Vec::new();
        let mut boolean = Vec::new();
        let mut cut = 0;
        for sweep in sweeps {
            let solids = self.family_sweep(sweep);
            if !sweep.void {
                boolean.push(matches!(sweep.kind, SweepKind::Revolve { angle, .. } if angle < std::f64::consts::TAU));
                forms.push(solids);
                continue;
            }
            for tool in solids {
                for solid in forms.iter_mut().flatten() {
                    *solid = self.add(format!("IFCBOOLEANRESULT(.DIFFERENCE.,#{solid},#{tool})"));
                }
            }
            cut = forms.len();
        }
        let mut kind = "SweptSolid";
        for (i, form) in forms.iter_mut().enumerate() {
            if i < cut || boolean[i] {
                kind = "SolidModel";
                for solid in form {
                    *solid = self.add(format!("IFCCSGSOLID(#{solid})"));
                }
            }
        }
        (kind, forms)
    }

    fn family_sweep(&mut self, s: &Sweep) -> Vec<u64> {
        let pos = self.recipe_axes(s.frame.origin, s.frame.z, s.frame.x);
        let axis_ref = |w: &mut Self, p: u64, dir: P2| {
            let d = w.add(format!("IFCDIRECTION(({},{},0.))", ratio(dir.0), ratio(dir.1)));
            w.add(format!("IFCAXIS1PLACEMENT(#{p},#{d})"))
        };
        let (entity, axis, opposite, extent) = match s.kind {
            SweepKind::Extrude(length) => ("IFCEXTRUDEDAREASOLID", self.z, None, real(length)),
            SweepKind::Revolve { axis: [p, q], angle } => {
                let p0 = self.add(format!("IFCCARTESIANPOINT(({},{},0.))", real(p.0), real(p.1)));
                let dir = (q - p).unit();
                let axis = axis_ref(self, p0, dir);
                if angle < std::f64::consts::TAU {
                    ("IFCREVOLVEDAREASOLID", axis, Some(axis_ref(self, p0, dir * -1.)), ratio(angle * 0.5))
                } else {
                    ("IFCREVOLVEDAREASOLID", axis, None, ratio(angle))
                }
            }
        };
        s.profiles
            .iter()
            .map(|p| {
                let profile = self.recipe_profile(p);
                let first = self.add(format!("{entity}(#{profile},#{pos},#{axis},{extent})"));
                match opposite {
                    None => first,
                    Some(other) => {
                        let second = self.add(format!("{entity}(#{profile},#{pos},#{other},{extent})"));
                        self.add(format!("IFCBOOLEANRESULT(.UNION.,#{first},#{second})"))
                    }
                }
            })
            .collect()
    }
}
