//! Bounding boxes for point lookup, cutting projected polygons, and overlaying two faces.

use crate::geom::{self, P2};

use super::{Facet, Plane, facet_plane_from, overlaps, range, segment_breaks};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FacetIndex {
    root: Option<Box<Node>>,
}

#[derive(Clone, Debug, PartialEq)]
struct Node {
    bounds: [f64; 4],
    contents: Contents,
}

#[derive(Clone, Debug, PartialEq)]
enum Contents {
    Items(Vec<([f64; 4], usize)>),
    Branch(Box<[Node; 2]>),
}

impl Node {
    fn make(items: &mut [([f64; 4], usize)]) -> Self {
        let bounds = items.iter().fold(items[0].0, |[s0, h0, s1, h1], &([a, b, c, d], _)| [s0.min(a), h0.min(b), s1.max(c), h1.max(d)]);
        let contents = if items.len() <= 8 {
            Contents::Items(items.to_vec())
        } else {
            let [s0, h0, s1, h1] = range(items.iter().map(|&([a, b, c, d], _)| P2(a + c, b + d)));
            let axis = usize::from(h1 - h0 > s1 - s0);
            // Split by centres, with the original order breaking ties deterministically.
            let centre = |(item, _): &([f64; 4], usize)| item[axis] + item[axis + 2];
            let middle = items.len() / 2;
            items.select_nth_unstable_by(middle, |a, b| centre(a).total_cmp(&centre(b)).then(a.1.cmp(&b.1)));
            let (left, right) = items.split_at_mut(middle);
            Contents::Branch(Box::new([Self::make(left), Self::make(right)]))
        };
        Self { bounds, contents }
    }

    fn collect(&self, meets: &impl Fn([f64; 4]) -> bool, found: &mut Vec<usize>) {
        if !meets(self.bounds) {
            return;
        }
        match &self.contents {
            Contents::Items(items) => found.extend(items.iter().filter(|(bounds, _)| meets(*bounds)).map(|(_, i)| *i)),
            Contents::Branch(nodes) => {
                for node in nodes.iter() {
                    node.collect(meets, found);
                }
            }
        }
    }
}

impl FacetIndex {
    pub(crate) fn new(facets: &[Facet]) -> Self {
        Self::from_bounds(facets.iter().map(|(ring, _)| range(ring.iter().copied())))
    }

    pub(crate) fn of_rings(rings: &[Vec<P2>]) -> Self {
        Self::from_bounds(rings.iter().map(|ring| range(ring.iter().copied())))
    }

    pub(super) fn from_bounds(bounds: impl Iterator<Item = [f64; 4]>) -> Self {
        let mut items: Vec<_> = bounds.zip(0..).collect();
        let root = (!items.is_empty()).then(|| Box::new(Node::make(&mut items)));
        Self { root }
    }

    /// Candidate facets in their original order, for [minimum station, minimum height, maximum station, maximum height].
    pub(crate) fn overlapping(&self, bounds: [f64; 4]) -> Vec<usize> {
        self.meeting(|b| overlaps(b, bounds))
    }

    fn meeting(&self, meets: impl Fn([f64; 4]) -> bool) -> Vec<usize> {
        let mut found = Vec::new();
        if let Some(root) = &self.root {
            root.collect(&meets, &mut found);
        }
        found.sort_unstable();
        found
    }

    pub(crate) fn overlapping_ring(&self, ring: &[P2]) -> Vec<usize> {
        self.overlapping(range(ring.iter().copied()))
    }

    /// Candidates for a convex ring, as [`Self::overlapping_ring`] finds them, less those that lie off one of its sides: the box
    /// of a long strip across a face meets most of its facets, the strip itself few.
    pub(crate) fn overlapping_convex(&self, ring: &[P2]) -> Vec<usize> {
        // A ring of many sides is round, and its box says enough.
        const SIDES: usize = 32;
        if ring.len() > SIDES {
            return self.overlapping_ring(ring);
        }
        let turn = if geom::area(ring) < 0.0 { -1.0 } else { 1.0 };
        // An edge that clipping left running back on another is no side: the ring lies on the wrong side of it.
        let sides: Vec<_> = geom::ring_edges(ring)
            .map(|(a, b)| (a, (b - a) * turn))
            .filter(|(a, way)| ring.iter().all(|q| way.cross(*q - *a) >= -super::EPS * way.length()))
            .collect();
        let bounds = range(ring.iter().copied());
        self.meeting(|b| {
            overlaps(b, bounds)
                && sides.iter().all(|&(a, way)| {
                    // The corner of the box that lies furthest in.
                    let q = P2(if way.1 > 0.0 { b[0] } else { b[2] }, if way.0 > 0.0 { b[3] } else { b[1] });
                    way.cross(q - a) >= -super::EPS * way.length()
                })
        })
    }

    pub(crate) fn plane(&self, facets: &[Facet], size: P2, at: P2) -> Plane {
        let q = P2(at.0.clamp(0.0, size.0), at.1.clamp(0.0, size.1));
        let hits = self.overlapping([q.0, q.1, q.0, q.1]);
        facet_plane_from(hits.into_iter().filter_map(|i| facets.get(i)), size, at)
    }

    pub(crate) fn breaks(&self, facets: &[Facet], a: P2, b: P2) -> Vec<f64> {
        let hits = self.overlapping(range([a, b].into_iter()));
        let edges = hits.into_iter().filter_map(|i| facets.get(i)).flat_map(|(ring, _)| geom::ring_edges(ring));
        let mut breaks = Vec::new();
        segment_breaks(edges, a, b, &mut breaks);
        breaks.sort_by(f64::total_cmp);
        breaks.dedup_by(|a, b| (*a - *b).abs() <= super::EPS);
        breaks
    }
}
