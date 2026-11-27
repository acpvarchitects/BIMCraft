//! Through-cuts between parallel extrusions can be swept as one profile with holes.
use super::{Family, Frame, Node, Val, forms::FormKind, number};
use crate::csg::Meter;
use crate::geom::{self, P2, Region};
use crate::model::TOL;
use crate::view3d::{dot, sub};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone)]
pub(super) struct Extrusion {
    pub regions: Vec<Region>,
    /// Face keys, grouped by region and then by ring (outer first).
    pub edges: Vec<Vec<Vec<super::FormFace>>>,
    pub guid: crate::ids::Guid,
    pub frame: Frame,
    pub from: f64,
    pub to: f64,
}

/// One cache per build. The budget for proving holes disjoint is separate from the ordinary cutting budget.
#[derive(Default)]
pub(super) struct Profiles {
    shapes: HashMap<usize, Option<Extrusion>>,
    checks: Meter,
}

impl Profiles {
    pub fn through<'a>(
        &mut self,
        family: &'a Family,
        body: usize,
        cutters: impl Iterator<Item = usize>,
        values: &BTreeMap<String, Val>,
        read: &mut HashMap<&'a str, Result<Node, String>>,
        mut removed: Option<&mut Vec<usize>>,
    ) -> Option<Extrusion> {
        let mut cutters = cutters.peekable();
        cutters.peek()?;
        let shape = |i: usize, read: &mut HashMap<&'a str, Result<Node, String>>| {
            let f = family.forms.get(i)?;
            if !f.mesh.is_empty() || f.kind() != FormKind::Extrusion {
                return None;
            }
            let mut num = |e: &'a super::Expr| number(e, values, read);
            let (regions, edges) = f.loops_tagged(&mut num).ok()?;
            let mut edges = edges.into_iter();
            let edges = regions.iter().map(|r| edges.by_ref().take(1 + r.holes.len()).collect()).collect();
            Some(Extrusion {
                regions,
                edges,
                guid: f.guid,
                frame: family.frame(&f.host).ok()?,
                from: num(&f.from).ok()?,
                to: num(&f.to).ok()?,
            })
        };
        self.checks.work(1).ok()?;
        let mut body = self.shapes.entry(body).or_insert_with(|| shape(body, read)).as_ref()?.clone();
        let mut drilled = false;
        for i in cutters {
            self.checks.work(1).ok()?;
            let cutter = self.shapes.entry(i).or_insert_with(|| shape(i, read)).as_ref()?;
            if body.add_holes(cutter, &mut self.checks)? {
                drilled = true;
                if let Some(found) = removed.as_deref_mut() {
                    found.push(i);
                }
            }
        }
        if !drilled {
            return None;
        }
        let count = super::rings(&body.regions).map(Vec::len).sum::<usize>();
        self.checks.work(count.checked_mul(count)?).ok()?;
        // The cap triangulator snaps corners within TOL and splits an edge near a nonincident corner. A swept
        // side keeps the authored edge, so fall back where a cap could acquire a different boundary.
        for ring in super::rings(&body.regions) {
            for (i, point) in ring.iter().enumerate() {
                for (j, (a, b)) in geom::ring_edges(ring).enumerate() {
                    let next = (j + 1) % ring.len();
                    if (i == j && a.dist(b) <= TOL) || (i != j && i != next && near_segment(*point, a, b)) {
                        return None;
                    }
                }
            }
        }
        Some(body)
    }
}

impl Extrusion {
    /// None sends every cut on the body back to CSG, including earlier candidate holes.
    fn add_holes(&mut self, tool: &Self, checks: &mut Meter) -> Option<bool> {
        let sign = if tool.frame.z == self.frame.z {
            1.0
        } else if tool.frame.z == self.frame.z.map(|x| -x) {
            -1.0
        } else {
            return None;
        };
        let offset = dot(sub(tool.frame.origin, self.frame.origin), self.frame.z);
        let (a, b) = (offset + sign * tool.from, offset + sign * tool.to);
        if a.max(b) < self.from || a.min(b) > self.to {
            return Some(false);
        }
        let mut added = false;
        for (profile_index, profile) in tool.regions.iter().enumerate() {
            checks.work(profile.outer.len()).ok()?;
            let mut ring: Vec<_> = if self.frame == tool.frame {
                profile.outer.clone()
            } else {
                profile
                    .outer
                    .iter()
                    .map(|p| {
                        let v = sub(tool.frame.point(*p, 0.), self.frame.origin);
                        P2(dot(v, self.frame.x), dot(v, self.frame.y))
                    })
                    .collect()
            };
            let first = *ring.first()?;
            let mut inside = None;
            for (i, region) in self.regions.iter().enumerate() {
                let loops = std::iter::once(&region.outer).chain(&region.holes);
                for boundary in loops {
                    checks.work(ring.len().checked_mul(boundary.len())?).ok()?;
                    if meet(&ring, boundary) {
                        return None;
                    }
                }
                if geom::contains(&ring, *region.outer.first()?) {
                    return None;
                }
                if geom::contains(&region.outer, first) {
                    if region.holes.iter().any(|h| h.first().is_some_and(|p| geom::contains(&ring, *p)) || geom::contains(h, first)) {
                        return None;
                    }
                    inside = Some(i);
                }
            }
            let Some(i) = inside else { continue };
            if a.min(b) > self.from || a.max(b) < self.to || !profile.holes.is_empty() {
                return None;
            }
            let mut edges: Vec<_> = tool.edges.get(profile_index)?.first()?.iter().map(|edge| super::faces::cut(tool.guid, edge)).collect();
            if geom::area(&ring) > 0. {
                ring.reverse();
                super::faces::reverse_edges(&mut edges);
            }
            self.edges[i].push(edges);
            self.regions[i].holes.push(ring);
            added = true;
        }
        Some(added)
    }
}

fn near_segment(p: P2, a: P2, b: P2) -> bool {
    p.0 >= a.0.min(b.0) - TOL
        && p.0 <= a.0.max(b.0) + TOL
        && p.1 >= a.1.min(b.1) - TOL
        && p.1 <= a.1.max(b.1) + TOL
        && geom::dist_to_segment(p, a, b) <= TOL
}

/// Edges touching, crossing or within the cap triangulator's corner tolerance all require the ordinary cut.
fn meet(a: &[P2], b: &[P2]) -> bool {
    geom::ring_edges(a).any(|(p, q)| {
        geom::ring_edges(b).any(|(r, s)| {
            let side = |from: P2, to: P2, v: P2| (to - from).cross(v - from);
            side(p, q, r) * side(p, q, s) < 0. && side(r, s, p) * side(r, s, q) < 0.
                || near_segment(p, r, s)
                || near_segment(q, r, s)
                || near_segment(r, p, q)
                || near_segment(s, p, q)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Family, MeshKernel, Piece};
    use crate::{
        csg::Meter,
        geom::{self, P2},
        view3d::slice,
    };
    use serde_json::{Value, json};
    use std::collections::HashMap;

    fn slab(cutters: Vec<Value>) -> Family {
        let mut forms =
            vec![json!({"profile":[[0,0],[1000,0],[1000,1000],[0,1000]],"from":0,"to":100,"material":"Steel","visibility":{"fine":false}})];
        forms.extend(cutters);
        serde_json::from_value(json!({"forms":forms,"types":{"A":{}}})).unwrap()
    }

    fn cutter(x: f64, from: f64) -> Value {
        json!({"profile":[[x,300],[x+200.,300],[x+200.,550],[x,550]],"from":from,"to":110,"void":true})
    }

    fn build(family: &Family, kernel: &MeshKernel) -> Vec<Piece> {
        family.build(kernel, &family.values("A", &Default::default()).unwrap(), &mut HashMap::new(), &mut Meter::default()).unwrap()
    }

    #[test]
    fn pockets_overlaps_touching_and_oblique_tools_take_the_original_boolean_path() {
        let round = json!({"sketch":[{"centre":[300,410],"radius":80}],"from":-10,"to":110,"void":true});
        let oblique = json!({"profile":[[100,0],[900,0],[900,100],[100,100]],"plane":"xz","from":-500,"to":100,"void":true});
        for cuts in [
            vec![round.clone(), cutter(650., 50.)],
            vec![round.clone(), cutter(650., 100.)],
            vec![cutter(100., 0.), cutter(250., 0.)],
            vec![cutter(100., 0.), cutter(300., 0.)],
            vec![cutter(0., 0.)],
            vec![cutter(900., 0.)],
            vec![round, oblique],
        ] {
            let f = slab(cuts);
            let v = f.values("A", &Default::default()).unwrap();
            let (mut tried, mut direct) = (Meter::default(), Meter::default());
            let optimized = f.build(&MeshKernel::PROFILE, &v, &mut HashMap::new(), &mut tried).unwrap();
            let original = f.build(&MeshKernel::BASELINE, &v, &mut HashMap::new(), &mut direct).unwrap();
            assert_eq!(optimized, original);
            assert_eq!(tried, direct, "profile eligibility must not spend the fallback's CSG budget");
        }
    }

    #[test]
    fn an_early_hidden_or_host_only_void_never_becomes_a_profile_hole() {
        let f = slab(vec![cutter(200., 0.)]);
        let mut early = f.clone();
        early.forms.swap(0, 1);
        let mut hidden = cutter(200., 0.);
        hidden["visible"] = json!(0);
        let mut host = cutter(200., 0.);
        host["cuts"] = json!("host");
        for f in [early, slab(vec![hidden]), slab(vec![host])] {
            let actual = build(&f, &MeshKernel::PROFILE);
            assert_eq!(actual, build(&f, &MeshKernel::BASELINE));
            assert_eq!(actual[0].tris.len(), 12);
        }
    }

    #[test]
    fn the_profile_hole_keeps_the_same_vertical_section_and_piece_appearance() {
        let f = slab(vec![cutter(200., 0.)]);
        let p = build(&f, &MeshKernel::PROFILE).remove(0);
        let old = build(&f, &MeshKernel::BASELINE).remove(0);
        for piece in [&old, &p] {
            let section = slice(&piece.tris, P2(0., 410.), P2(1., 0.), 1000.).unwrap();
            let area = section.iter().map(|loop_| geom::area(loop_).abs()).sum::<f64>();
            assert_eq!(section.len(), 2);
            assert!((area - 800. * 100.).abs() < 1e-6);
            assert_eq!(piece.caps, piece.tris.len());
            assert!(!piece.round);
        }
        assert_eq!((&p.outline, &p.holes, &p.vis, &p.material), (&old.outline, &old.holes, &old.vis, &old.material));
        let mut edges: HashMap<_, (u32, i32)> = HashMap::new();
        for tri in &p.tris {
            for i in 0..3 {
                let (a, b) = (tri[i].map(f64::to_bits), tri[(i + 1) % 3].map(f64::to_bits));
                let edge = edges.entry(if a < b { (a, b) } else { (b, a) }).or_default();
                edge.0 += 1;
                edge.1 += if a < b { 1 } else { -1 };
            }
        }
        assert!(edges.values().all(|v| *v == (2, 0)));
    }

    #[test]
    #[ignore = "timing comparison; run on an idle machine with --nocapture"]
    fn time_through_openings_against_mesh_booleans() {
        use std::{hint::black_box, time::Instant};
        let cases: Vec<_> =
            (0..32).map(|i| slab(vec![json!({"sketch":[{"centre":[300+i,400],"radius":80+i}],"from":-10,"to":110,"void":true})])).collect();
        let run = |kernel: &MeshKernel| {
            let now = Instant::now();
            for f in &cases {
                black_box(build(f, kernel));
            }
            now.elapsed()
        };
        run(&MeshKernel::BASELINE);
        run(&MeshKernel::PROFILE);
        for n in 0..6 {
            let (before, after) = if n % 2 == 0 {
                (run(&MeshKernel::BASELINE), run(&MeshKernel::PROFILE))
            } else {
                let after = run(&MeshKernel::PROFILE);
                (run(&MeshKernel::BASELINE), after)
            };
            println!("32 circular openings: BSP {before:?}, profile {after:?}");
        }
    }
}
