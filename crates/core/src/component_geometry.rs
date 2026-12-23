//! Per-operation reuse of family geometry, bound to an immutable model snapshot.
mod index;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use crate::family::{Fineness, Piece};
use crate::geom::P2;
use crate::model::{Component, Id, Model};

/// What a shape is the shape of: its family, its type, whether it is mirrored, and the values its family evaluates.
pub(crate) type Key = (String, String, bool, String);

/// GEO-2c-2b: the fineness each component of a 3D scene is drawn at, by id, where it isn't the default.
pub(crate) type Finer = BTreeMap<Id, Fineness>;

/// GEO-2c-2b: what refining a 3D view reads of a shape's default build: its key, the box round its triangles in its family's
/// axes (none: it has none) and what its curves recorded ([`Built::needs`]).
#[derive(Debug)]
pub(crate) struct Coarse {
    pub(crate) key: Arc<Key>,
    pub(crate) bounds: Option<[[f64; 3]; 2]>,
    pub(crate) needs: crate::family::fineness::Needs,
}

/// One local family shape and every component that places it. Mirroring and instance parameters
/// are part of the shape key; rotation and translation belong to the placement. GEO-2c-2b: so is the fineness it is built at,
/// so copies in one band share a shape and copies in two are two. The scene finds its copies an element at a time
/// ([`SharedComponents::key`]); the whole set is what the tests hold that to.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct SharedComponents {
    pub(crate) shapes: Vec<Arc<Built>>,
    /// Local triangle bounds for each shape, used to bound placed instances without expanding triangles.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) bounds: Vec<Option<[[f64; 3]; 2]>>,
    pub(crate) instances: Vec<ComponentInstance>,
    /// Each shape's key and fineness, and where it is in `shapes`. The scene now finds copies an element at a time, so only
    /// what the tests check of the whole set reads it.
    #[allow(dead_code)]
    pub(crate) keys: BTreeMap<(Key, Fineness), usize>,
    /// GEO-2c-2b: each instance's default build, as refining reads it, and the fineness it is drawn at: the one asked of it, or
    /// the default where that builds it no otherwise.
    #[allow(dead_code)]
    pub(crate) coarse: Vec<(Arc<Coarse>, Fineness)>,
}

/// A copy of a local shape: `owner`'s, at `at`, its shape's axes taken to `axes` (each square to the others, any length, so a
/// copy may be turned, and stretched along an axis as a run's tube is along its line).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ComponentInstance {
    pub(crate) owner: Id,
    pub(crate) shape: usize,
    pub(crate) at: [f64; 3],
    pub(crate) axes: [[f64; 3]; 3],
}

impl ComponentInstance {
    /// A component's, where [`Model::component_placement`] puts it.
    pub(crate) fn placed(owner: Id, shape: usize, p: &crate::hosting::Placement) -> Self {
        Self { owner, shape, at: p.origin, axes: p.axes }
    }

    /// `p` placed. For a turn this is, to the last bit, `at + (x cos - y sin, x sin + y cos, z)` as a component's pieces are
    /// placed: what the extra terms add is zero.
    pub(crate) fn place(&self, p: [f64; 3]) -> [f64; 3] {
        let [a, b, c] = self.axes;
        std::array::from_fn(|i| self.at[i] + p[0] * a[i] + p[1] * b[i] + p[2] * c[i])
    }

    /// A normal (unit) of the shape, of the copy: square to the copy's surfaces however it is stretched.
    pub(crate) fn normal(&self, n: [f64; 3]) -> [f64; 3] {
        let [a, b, c] = self.axes;
        let w = |v: [f64; 3]| 1.0 / (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
        let (wa, wb, wc) = (n[0] * w(a), n[1] * w(b), n[2] * w(c));
        crate::view3d::unit(std::array::from_fn(|i| a[i] * wa + b[i] * wb + c[i] * wc))
    }

    /// The other way: a normal of the copy, of its shape.
    pub(crate) fn local_normal(&self, n: [f64; 3]) -> [f64; 3] {
        let dot = |v: [f64; 3]| v[0] * n[0] + v[1] * n[1] + v[2] * n[2];
        let [a, b, c] = self.axes;
        crate::view3d::unit([dot(a), dot(b), dot(c)])
    }

    /// Whether its axes span space, so a normal can be placed.
    pub(crate) fn solid(&self) -> bool {
        self.axes.iter().all(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).is_normal()) && self.at.iter().all(|v| v.is_finite())
    }

    pub(crate) fn bounds(&self, local: [[f64; 3]; 2]) -> [[f64; 3]; 2] {
        let mut world = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
        for k in 0..8 {
            let corner = std::array::from_fn(|axis| local[(k >> axis) & 1][axis]);
            let p = self.place(corner);
            for axis in 0..3 {
                world[0][axis] = world[0][axis].min(p[axis]);
                world[1][axis] = world[1][axis].max(p[axis]);
            }
        }
        world
    }
}

impl SharedComponents {
    pub(crate) fn key(model: &Model, c: &Component) -> Key {
        model.shape_key(c)
    }

    /// Build each local shape once, each component's at the fineness `chosen` names (GEO-2c-2b; the default where it names
    /// none), through a 3D scene's [`Components::for_3d`]. No triangles are placed or copied for the instances here.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn new(model: &Model, chosen: Option<&Finer>, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Self> {
        let mut components = Components::for_3d(model, chosen);
        let mut shapes = Vec::new();
        let mut bounds = Vec::new();
        let mut indices = BTreeMap::new();
        let mut instances = Vec::new();
        let mut coarse = Vec::new();
        let mut defaults: HashMap<Key, Arc<Coarse>> = HashMap::new();
        for (i, (owner, element)) in model.elements.iter().enumerate() {
            if i % 256 == 0 && cancelled() {
                return None;
            }
            let crate::model::Element::Component(c) = element else { continue };
            let key = Self::key(model, c);
            let plain = match defaults.get(&key) {
                Some(p) => Arc::clone(p),
                None => {
                    let shared = Arc::new(key.clone());
                    let default = components.built(&shared, c, Fineness::DEFAULT);
                    let p = Arc::new(Coarse { key: shared, bounds: default.bounds, needs: default.needs });
                    defaults.insert(key.clone(), Arc::clone(&p));
                    p
                }
            };
            let asked = chosen.and_then(|f| f.get(owner)).copied().unwrap_or(Fineness::DEFAULT);
            let at = if asked.changes(plain.needs) { asked } else { Fineness::DEFAULT };
            let shape = match indices.get(&(key.clone(), at)) {
                Some(&n) => n,
                None => {
                    let n = shapes.len();
                    let pieces = components.built(&plain.key, c, at);
                    let local = pieces.pieces.iter().flat_map(|piece| piece.tris.iter().flatten());
                    let extent = local.fold(None, |state: Option<[[f64; 3]; 2]>, p| {
                        let [mut lo, mut hi] = state.unwrap_or([*p, *p]);
                        for axis in 0..3 {
                            lo[axis] = lo[axis].min(p[axis]);
                            hi[axis] = hi[axis].max(p[axis]);
                        }
                        Some([lo, hi])
                    });
                    bounds.push(extent);
                    shapes.push(pieces);
                    indices.insert((key, at), n);
                    n
                }
            };
            instances.push(ComponentInstance::placed(*owner, shape, &model.component_placement(c)));
            coarse.push((plain, at));
        }
        (!cancelled()).then_some(Self { shapes, bounds, instances, keys: indices, coarse })
    }
}

/// The local form envelope of each family and type that components with no values of their own use, found once for a whole
/// pass over the model: most of a project's, each found without a key made for it, and no chunk of the pass finding it again.
pub(crate) type PlainEnvelopes<'a> = std::collections::HashMap<(&'a str, &'a str), Option<[[f64; 3]; 2]>>;

/// [`PlainEnvelopes`] of `components`. None when `cancelled`.
pub(crate) fn plain_envelopes<'a>(
    m: &Model,
    components: impl Iterator<Item = &'a Component>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<PlainEnvelopes<'a>> {
    let mut plain = PlainEnvelopes::new();
    for (i, c) in components.filter(|c| c.params.is_empty()).enumerate() {
        if i % 256 == 0 && cancelled() {
            return None;
        }
        plain.entry((c.family.as_str(), c.type_name.as_str())).or_insert_with(|| local_envelope(m, c));
    }
    Some(plain)
}

pub(crate) fn local_envelope(m: &Model, c: &Component) -> Option<[[f64; 3]; 2]> {
    let family = m.families.get(&c.family)?;
    let values = family.values(&c.type_name, &c.params).ok()?;
    family.conservative_bounds(&values)
}

/// A component's local pieces as built, and what a plan reads of them without going through their triangles again: the box
/// round their triangles (none when they have none) and their lowest bottom and highest top (infinity and minus infinity).
pub(crate) struct Built {
    pub(crate) pieces: Vec<Piece>,
    pub(crate) bounds: Option<[[f64; 3]; 2]>,
    pub(crate) heights: (f64, f64),
    /// What its curves recorded as it was built: which finenesses would build it otherwise (cp's review of #88).
    pub(crate) needs: crate::family::fineness::Needs,
    /// FE-16c-2: its faces that face up, found from its triangles the first time a plan asks for a painted one's pattern, then
    /// kept with it, so a redraw or a pan finds them again in none of its triangles ([`Built::up_faces`]).
    up: std::sync::OnceLock<Arc<Vec<UpFace>>>,
    /// FE-16c-2: the lines of each model fill pattern a plan has drawn over its faces that face up, each face's in its family's
    /// axes, kept by the pattern ([`Built::pattern_lines`]).
    lines: Mutex<Vec<(crate::fills::FillPattern, Arc<PatternLines>)>>,
    /// About how many bytes `up` and `lines` take as they are filled, which the store charges its shape with beside what its
    /// pieces take ([`Store::charge_grown`]; ec's review of FE-16c-2).
    extra: std::sync::atomic::AtomicUsize,
}

/// FE-16c-2: a fill pattern's lines over each of a build's faces that face up, in its family's axes.
pub(crate) type PatternLines = Vec<Vec<[P2; 2]>>;

/// FE-16c-2: one face of a built piece that faces up within a degree, as a plan sees it: the piece it is of (its place in
/// the build), its key, its family's paint of it (FE-16c-1; empty, none), its height, and what it covers in plan, as its
/// triangles (convex, for cutting what stands over it out) and as the rings round them (for its pattern's lines).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct UpFace {
    pub(crate) piece: usize,
    pub(crate) face: crate::family::FormFace,
    pub(crate) paint: String,
    pub(crate) z: f64,
    pub(crate) tris: Vec<Vec<P2>>,
    pub(crate) rings: Vec<Vec<P2>>,
    /// What of it a plan sees where every piece of its build is drawn: less what a higher piece, or a higher face of its own
    /// piece, covers.
    pub(crate) shown: Vec<Vec<P2>>,
}

impl UpFace {
    /// What of it a plan sees under `pieces` (the ones it draws, each piece of its build's place among them in `at`): less the
    /// outlines of the other pieces higher than it, and its own piece's faces among `up` higher than it.
    pub(crate) fn seen(&self, pieces: &[&Piece], at: &[Option<usize>], up: &[UpFace]) -> Vec<Vec<P2>> {
        let mine = at.get(self.piece).copied().flatten();
        let meets = |ring: &[P2]| self.rings.iter().any(|r| boxes_meet(r, ring));
        // What a higher piece covers seen from above: its triangles that face up and reach over this face (so a hole through
        // it covers nothing); a piece of no triangles (a plan's), its outline less its holes (ec's review of #91).
        let z = self.z;
        let covers = |q: &Piece| -> Vec<Vec<P2>> {
            if q.tris.is_empty() {
                return q.holes.iter().fold(vec![q.outline.clone()], |rings, h| crate::walls::minus(&rings, h));
            }
            let tris: Vec<Vec<P2>> = q
                .tris
                .iter()
                .filter(|t| {
                    use crate::view3d::{cross, sub};
                    cross(sub(t[1], t[0]), sub(t[2], t[0]))[2] > 1e-9 && t.iter().any(|p| p[2] > z + 1e-6)
                })
                .map(|t| t.iter().map(|p| P2(p[0], p[1])).collect())
                .collect();
            // Joined into the rings round them (few, where they were many), outer ones less the holes in them: each hole taken
            // from the smallest outer ring round it only, so an island standing in a hole (itself an outer ring) still covers.
            let rings = boundary(&tris);
            let (outer, holes): (Vec<Vec<P2>>, Vec<Vec<P2>>) = rings.into_iter().partition(|r| crate::geom::area(r) > 0.0);
            let mut left: Vec<Vec<Vec<P2>>> = outer.iter().map(|r| vec![r.clone()]).collect();
            for h in &holes {
                let mut h = h.clone();
                h.reverse();
                // Round it: holding most of its corners (a corner may touch the ring it is a hole in).
                let round = |r: &[P2]| 2 * h.iter().filter(|p| crate::geom::contains(r, **p)).count() > h.len();
                let around = outer
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| round(r))
                    .min_by(|(_, a), (_, b)| crate::geom::area(a).total_cmp(&crate::geom::area(b)))
                    .map(|(i, _)| i);
                // None found round it (it shouldn't be), it is taken from them all, as before.
                for (i, parts) in left.iter_mut().enumerate() {
                    if around.is_none_or(|k| k == i) {
                        *parts = crate::walls::minus(parts, &h);
                    }
                }
            }
            left.into_iter().flatten().collect()
        };
        let over: Vec<Vec<P2>> = pieces
            .iter()
            .enumerate()
            .filter(|(j, q)| Some(*j) != mine && q.top > z + 1e-6)
            .flat_map(|(_, q)| covers(q))
            .chain(up.iter().filter(|v| v.piece == self.piece && v.z > z + 1e-6).flat_map(|v| v.tris.iter().cloned()))
            .filter(|ring| meets(ring))
            .collect();
        if over.is_empty() {
            return self.rings.clone();
        }
        over.iter().fold(self.tris.clone(), |left, ring| crate::walls::minus(&left, ring))
    }
}

/// Whether the boxes round two sets of points overlap.
fn boxes_meet(a: &[P2], b: &[P2]) -> bool {
    let bounds = |pts: &[P2]| {
        pts.iter().fold((P2(f64::INFINITY, f64::INFINITY), P2(f64::NEG_INFINITY, f64::NEG_INFINITY)), |(lo, hi), q| {
            (P2(lo.0.min(q.0), lo.1.min(q.1)), P2(hi.0.max(q.0), hi.1.max(q.1)))
        })
    };
    let ((alo, ahi), (blo, bhi)) = (bounds(a), bounds(b));
    alo.0 <= bhi.0 && blo.0 <= ahi.0 && alo.1 <= bhi.1 && blo.1 <= ahi.1
}

/// FE-16c-2: a component's faces that face up, as a plan draws its painted ones' patterns: its build's, in its family's axes,
/// and where it is placed (upright), or found from its pieces placed (tilted).
pub(crate) enum Tops {
    Local(Arc<Built>, crate::hosting::Placement),
    Placed(Vec<UpFace>),
}

/// How near straight up a face's normal is to be for a plan to draw its pattern: within a degree.
pub(crate) fn facing(n: [f64; 3], toward: [f64; 3]) -> bool {
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    len > 1e-12 && (n[0] * toward[0] + n[1] * toward[1] + n[2] * toward[2]) / len >= 1f64.to_radians().cos()
}

/// The faces of `pieces` that face up within a degree ([`UpFace`]), each piece's by its key; a piece with no keys, its
/// triangles one face, `all`.
pub(crate) fn up_faces(pieces: &[Piece]) -> Vec<UpFace> {
    use crate::view3d::{cross, sub};
    let mut out: Vec<UpFace> = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        let tagged = p.faces.len() == p.tris.len();
        let mut by: BTreeMap<u32, usize> = BTreeMap::new();
        for (j, t) in p.tris.iter().enumerate() {
            if !facing(cross(sub(t[1], t[0]), sub(t[2], t[0])), [0.0, 0.0, 1.0]) {
                continue;
            }
            let k = if tagged { p.faces[j] } else { u32::MAX };
            let at = *by.entry(k).or_insert_with(|| {
                let face = if tagged {
                    p.keys.get(k as usize).cloned().unwrap_or(crate::family::FormFace::All)
                } else {
                    crate::family::FormFace::All
                };
                let paint = if tagged { p.paint.get(k as usize).cloned().unwrap_or_default() } else { String::new() };
                out.push(UpFace { piece: i, face, paint, z: f64::NEG_INFINITY, tris: Vec::new(), rings: Vec::new(), shown: Vec::new() });
                out.len() - 1
            });
            let u = &mut out[at];
            u.z = u.z.max(t[0][2]).max(t[1][2]).max(t[2][2]);
            let mut ring: Vec<P2> = t.iter().map(|q| P2(q[0], q[1])).collect();
            if crate::geom::area(&ring) < 0.0 {
                ring.reverse();
            }
            u.tris.push(ring);
        }
    }
    for u in &mut out {
        u.rings = boundary(&u.tris);
    }
    // What a plan sees of each with every piece drawn.
    let all: Vec<&Piece> = pieces.iter().collect();
    let at: Vec<Option<usize>> = (0..pieces.len()).map(Some).collect();
    let shown: Vec<Vec<Vec<P2>>> = out.iter().map(|u| u.seen(&all, &at, &out)).collect();
    for (u, shown) in out.iter_mut().zip(shown) {
        u.shown = shown;
    }
    out
}

/// The rings round triangles `tris` (each counter-clockwise), which share their edges' ends exactly: each edge no other
/// triangle has the other way round, joined end to end. The triangles themselves where they don't join up into rings.
fn boundary(tris: &[Vec<P2>]) -> Vec<Vec<P2>> {
    type Corner = (u64, u64);
    let key = |p: P2| -> Corner { (p.0.to_bits(), p.1.to_bits()) };
    let mut edges: HashMap<(Corner, Corner), (P2, P2)> = HashMap::new();
    for t in tris {
        for e in 0..t.len() {
            let (a, b) = (t[e], t[(e + 1) % t.len()]);
            if edges.remove(&(key(b), key(a))).is_none() {
                edges.insert((key(a), key(b)), (a, b));
            }
        }
    }
    let mut next: HashMap<Corner, Vec<(P2, P2)>> = HashMap::new();
    for (a, b) in edges.into_values() {
        next.entry(key(a)).or_default().push((a, b));
    }
    let mut rings = Vec::new();
    while let Some(start) = next.keys().next().copied() {
        let mut ring = Vec::new();
        let mut at = start;
        loop {
            let Some((a, b)) = next.get_mut(&at).and_then(Vec::pop) else { return tris.to_vec() };
            if next.get(&at).is_some_and(Vec::is_empty) {
                next.remove(&at);
            }
            ring.push(a);
            at = key(b);
            if at == start {
                break;
            }
            if ring.len() > 4 * tris.len() + 4 {
                return tris.to_vec();
            }
        }
        rings.push(ring);
    }
    rings
}

impl Built {
    pub(crate) fn new(pieces: Vec<Piece>, needs: crate::family::fineness::Needs) -> Self {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in pieces.iter().flat_map(|pc| pc.tris.iter().flatten()) {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let heights = pieces.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.bottom), hi.max(p.top)));
        Self {
            bounds: (lo[0] <= hi[0]).then_some([lo, hi]),
            heights,
            pieces,
            needs,
            up: std::sync::OnceLock::new(),
            lines: Mutex::new(Vec::new()),
            extra: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    /// About how many bytes its faces that face up and its patterns' lines take, kept beside its pieces.
    pub(crate) fn extra(&self) -> usize {
        self.extra.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// `more` bytes kept beside its pieces, and `less` let go: said to the store, which charges its shape with them.
    fn grew(&self, more: usize, less: usize) {
        use std::sync::atomic::Ordering::Relaxed;
        self.extra.fetch_add(more, Relaxed);
        // What goes was added when it came, so this never takes it below zero.
        self.extra.fetch_sub(less, Relaxed);
        mark_grown();
    }

    /// The lines model fill pattern `p` draws over what a plan sees of each of its faces that face up ([`UpFace::shown`]), in
    /// its family's axes from their zero, found once a pattern and kept with it. None where the pattern has more lines than a
    /// view can hold.
    pub(crate) fn pattern_lines(&self, p: &crate::fills::FillPattern) -> Option<Arc<PatternLines>> {
        let mut kept = self.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, lines)) = kept.iter().find(|(q, _)| q == p) {
            return Some(Arc::clone(lines));
        }
        let mut out = Vec::new();
        for u in self.up_faces().iter() {
            let [mut lo, mut hi] = [P2(f64::INFINITY, f64::INFINITY), P2(f64::NEG_INFINITY, f64::NEG_INFINITY)];
            for q in u.shown.iter().flatten() {
                (lo, hi) = (P2(lo.0.min(q.0), lo.1.min(q.1)), P2(hi.0.max(q.0), hi.1.max(q.1)));
            }
            out.push(crate::fills::strokes(p, &u.shown, 1.0, (lo, hi), 50_000)?);
        }
        let out = Arc::new(out);
        // A few patterns a build: the oldest goes past them.
        let less = if kept.len() >= 4 { lines_bytes(&kept.remove(0)) } else { 0 };
        kept.push((p.clone(), Arc::clone(&out)));
        let more = kept.last().map_or(0, lines_bytes);
        drop(kept);
        self.grew(more, less);
        Some(out)
    }

    /// Its faces that face up ([`up_faces`]), found once and kept with it.
    pub(crate) fn up_faces(&self) -> Arc<Vec<UpFace>> {
        if let Some(up) = self.up.get() {
            return Arc::clone(up);
        }
        let up = Arc::new(up_faces(&self.pieces));
        // The first to find them keeps them, and charges them.
        if self.up.set(Arc::clone(&up)).is_ok() {
            self.grew(up_bytes(&up), 0);
            return up;
        }
        self.up.get().map_or(up, Arc::clone)
    }
}

/// About how many bytes rings `r` take: the list's room and each ring's.
fn rings_bytes(r: &[Vec<P2>]) -> usize {
    std::mem::size_of_val(r) + r.iter().map(|q| q.capacity() * std::mem::size_of::<P2>()).sum::<usize>()
}

/// About how many bytes faces `up` take: the list's room and what each holds.
fn up_bytes(up: &[UpFace]) -> usize {
    std::mem::size_of::<Vec<UpFace>>()
        + std::mem::size_of_val(up)
        + up.iter().map(|u| rings_bytes(&u.tris) + rings_bytes(&u.rings) + rings_bytes(&u.shown) + u.paint.capacity()).sum::<usize>()
}

/// About how many bytes a pattern and its lines over a build's faces take.
fn lines_bytes((p, lines): &(crate::fills::FillPattern, Arc<PatternLines>)) -> usize {
    std::mem::size_of::<crate::fills::FillPattern>()
        + std::mem::size_of_val(p.lines.as_slice())
        + std::mem::size_of_val(lines.as_slice())
        + lines.iter().map(|l| l.capacity() * std::mem::size_of::<[P2; 2]>()).sum::<usize>()
}

/// About how many bytes `pieces` take: each piece, the room its lists hold (used or not), and what is in them.
pub(crate) fn estimate(pieces: &[Piece]) -> usize {
    use std::mem::size_of;
    let piece = |p: &Piece| {
        p.tris.capacity() * size_of::<[[f64; 3]; 3]>()
            + p.outline.capacity() * size_of::<P2>()
            + p.holes.capacity() * size_of::<Vec<P2>>()
            + p.holes.iter().map(|h| h.capacity() * size_of::<P2>()).sum::<usize>()
            + p.material.capacity()
            + p.nested.capacity() * size_of::<crate::ids::Guid>()
    };
    size_of::<Built>() + std::mem::size_of_val(pieces) + pieces.iter().map(piece).sum::<usize>()
}

/// What a plan found of one of its components: its key, whether it meets the plan's window, and the build it draws.
struct Seen {
    key: Arc<Key>,
    inside: Option<bool>,
    shown: Option<Arc<Built>>,
    /// Its envelope placed, once found (none inside: not known); from the index, where it was a candidate of it.
    placed: Option<Option<[[f64; 3]; 2]>>,
    /// Its model lines in its family's axes, once found.
    lines: Option<Arc<Vec<index::Line>>>,
    /// The box of its model lines and its adaptive family's curves made visible, placed (none inside: it has none), from the
    /// index, where it was a candidate of it: what a plan tests against its window and range before placing any of them.
    reach: Option<Option<index::Box3>>,
    /// Its adaptive family's curves made visible, in its family's axes, unmirrored, once found.
    curves: Option<Curves>,
}

impl Seen {
    fn new(key: Arc<Key>) -> Self {
        Seen { key, inside: None, shown: None, placed: None, lines: None, reach: None, curves: None }
    }
}

pub(crate) struct Components<'a> {
    model: &'a Model,
    local: HashMap<(Arc<Key>, Fineness), Arc<Built>>,
    /// The keys and finenesses not kept across drawings, looked for once.
    missing: std::collections::HashSet<(Arc<Key>, Fineness)>,
    /// GEO-2c: the fineness a view asks for, and the part of the model it shows (a plan's, or a section's: GEO-2c-2a). A
    /// component reaching into it is built at that fineness; the rest, which the view doesn't show, at the default.
    fine: Option<(Fineness, Shown)>,
    /// GEO-2g: the part of the plan a component has to reach into to be built and drawn: the view's screen and one more
    /// screen each way ([`window_of`]). None, all of it.
    window: Option<[P2; 2]>,
    /// GEO-2g: whether its default builds are kept across drawings, as a plan's are.
    keeps: bool,
    /// What it found of each component of the model's, by where the component is: each looked up once a drawing.
    seen: HashMap<usize, Seen>,
    /// The heights of the model's upright components with no values of their own over their family's zero, and the height of
    /// the family's origin, by family, type and mirroring: most of a project's, found without a key made for each. Not those
    /// of an adaptive family's, which their points shape, nor of a tilted one's.
    plain: HashMap<(&'a str, &'a str, bool), (f64, f64, f64)>,
    /// The points of each geometry's triangles that may be its farthest any way across or up ([`Components::extremes`]).
    extremes: BTreeMap<Key, Vec<[f64; 3]>>,
    envelopes: HashMap<Arc<Key>, Option<[[f64; 3]; 2]>>,
    /// Each piece's corners, each once, by geometry: what a tilted copy's heights and outline in plan are found from.
    corners: BTreeMap<Key, Vec<Vec<[f64; 3]>>>,
    /// Each key's model lines in its family's axes (ec's review of #88: found once a key, not once a question).
    lines: HashMap<Arc<Key>, Arc<Vec<index::Line>>>,
    /// GEO-2c-2b: a 3D scene's: the fineness each component is drawn at, by id (the default where it names none).
    chosen: Option<&'a Finer>,
    /// Charges the store, once the drawing is done, with what it kept beside the builds.
    _settle: Settle,
}

/// GEO-2c: what of the model a view shows, which a component's default build, placed, is to meet to be built finer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    /// A plan's: a box in plan.
    Plan([P2; 2]),
    /// A section's or an elevation's (GEO-2c-2a): its screen, in its own frame.
    Section(SectionWindow),
}

/// GEO-2c-2a: the part of the model a section's or an elevation's drawing shows, in its own frame: across its screen (along
/// its line) and up it, mm from the middle of the screen, narrowed by its crop; and toward the camera, from its far clip to
/// its line, as its picture keeps what is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SectionWindow {
    middle: [f64; 3],
    /// The picture's right, its up, and toward the camera.
    axes: [[f64; 3]; 3],
    across: (f64, f64),
    rise: (f64, f64),
    depth: (f64, f64),
}

impl SectionWindow {
    /// Of a picture through `cam` and `clip`, as [`crate::render::section_camera`] makes them: none where the camera isn't
    /// a number, or its screen is no size.
    fn of(cam: &crate::view3d::Camera, clip: &crate::view3d::Clip) -> Option<Self> {
        let k = cam.scale;
        let (back, right, up) = cam.axes();
        let (w, h) = (f64::from(cam.width), f64::from(cam.height));
        // Pixel columns and rows as mm from the middle, the crop's within the screen's (a crop that is no number, the screen).
        let across = ((clip.x.0.max(0.0) - w / 2.0) / k, (clip.x.1.min(w) - w / 2.0) / k);
        let rise = ((h / 2.0 - clip.y.1.min(h)) / k, (h / 2.0 - clip.y.0.max(0.0)) / k);
        let depth = (clip.far.map_or(f64::NEG_INFINITY, |f| clip.near - f), clip.near);
        let numbers = [across.0, across.1, rise.0, rise.1].iter().all(|v| v.is_finite())
            && cam.target.iter().chain(back.iter()).chain(right.iter()).chain(up.iter()).all(|v| v.is_finite())
            && !depth.1.is_nan();
        (k.is_finite() && k > 0.0 && numbers).then_some(SectionWindow { middle: cam.target, axes: [right, up, back], across, rise, depth })
    }

    /// Whether what lies within `corners` (a box's, placed) may show in it: their extent across, up and toward the camera
    /// meets its. One of no numbers isn't known to miss it.
    fn meets(&self, corners: impl IntoIterator<Item = [f64; 3]>) -> bool {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in corners {
            let d = [p[0] - self.middle[0], p[1] - self.middle[1], p[2] - self.middle[2]];
            for (k, a) in self.axes.iter().enumerate() {
                let v = d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
                if v.is_nan() {
                    return true;
                }
                (lo[k], hi[k]) = (lo[k].min(v), hi[k].max(v));
            }
        }
        let ranges = [self.across, self.rise, self.depth];
        (0..3).all(|k| !(lo[k] > ranges[k].1 || hi[k] < ranges[k].0))
    }
}

/// GEO-2c-2a: what a section's or an elevation's drawing builds its components at: the fineness its scale asks for, and the
/// part of the model it shows, a component reaching into which is built at it.
pub(crate) type SectionFine = (Fineness, SectionWindow);

/// GEO-2c-2a: what a section's or an elevation's drawing through `cam` and `clip`, `scale` px a mm (its drawing's, which the
/// picture under it shares at the screen's pixels), builds finer, and how finely: [`Fineness::for_view`] of its scale, as a
/// plan's. None where that is the default, or the camera isn't a number.
pub(crate) fn section_fine(scale: f64, cam: &crate::view3d::Camera, clip: &crate::view3d::Clip) -> Option<SectionFine> {
    let fineness = Fineness::for_view(scale);
    #[cfg(test)]
    if COARSE.with(std::cell::Cell::get) {
        return None;
    }
    (fineness != Fineness::DEFAULT).then(|| SectionWindow::of(cam, clip).map(|w| (fineness, w))).flatten()
}

/// GEO-2g: the part of the plan `view` builds and draws components in: its screen and one more screen each way, however it is
/// turned, so a pan of up to a screen shows them before the next drawing, and so do a pick, a hover, Tab and a snap near its
/// edge. None where the view isn't a number.
pub(crate) fn window_of(view: &crate::render::View) -> Option<[P2; 2]> {
    let (w, h) = (1.5 * f64::from(view.width) / view.scale, 1.5 * f64::from(view.height) / view.scale);
    let (sin, cos) = view.angle.to_radians().sin_cos();
    let (ex, ey) = (w * cos.abs() + h * sin.abs(), w * sin.abs() + h * cos.abs());
    let window = [P2(view.cx - ex, view.cy - ey), P2(view.cx + ex, view.cy + ey)];
    window.iter().all(|p| p.0.is_finite() && p.1.is_finite()).then_some(window)
}

/// Whether box `[lo, hi]` in plan meets `window`. NaN compares false either way: such a box isn't known to be out of it.
fn meets([a, b]: [P2; 2], [lo, hi]: [P2; 2]) -> bool {
    !(a.0 > hi.0 || b.0 < lo.0 || a.1 > hi.1 || b.1 < lo.1)
}

/// Box `b` in plan, a hair wider each way: the index's box round a component's lines placed holds them all, however placing
/// them again rounds.
fn in_plan(b: index::Box3) -> [P2; 2] {
    let tol = crate::model::TOL;
    [P2(b[0][0] - tol, b[0][1] - tol), P2(b[1][0] + tol, b[1][1] + tol)]
}

/// What a drawing's [`Components`] found and kept beside the builds (FE-16c-2), charged to the store as it goes, which then
/// keeps its budget.
struct Settle;

impl Drop for Settle {
    fn drop(&mut self) {
        settle_grown();
    }
}

impl<'a> Components<'a> {
    pub(crate) fn new(model: &'a Model) -> Self {
        // A test's twin of a section's picture, the whole scene's, builds its components as the section does.
        #[cfg(test)]
        let fine = WHOLE.with(std::cell::Cell::get).map(|(f, w)| (f, Shown::Section(w)));
        #[cfg(not(test))]
        let fine = None;
        Self {
            model,
            local: HashMap::new(),
            missing: Default::default(),
            fine,
            window: None,
            keeps: false,
            seen: HashMap::new(),
            plain: Default::default(),
            extremes: BTreeMap::new(),
            envelopes: HashMap::new(),
            corners: BTreeMap::new(),
            lines: HashMap::new(),
            chosen: None,
            _settle: Settle,
        }
    }

    /// GEO-2c-2b: for a 3D scene whose components are each drawn at the fineness `chosen` names (the default where it names
    /// none), what it builds kept across drawings, as a plan's are. With none, [`Components::new`]: each drawn as ever.
    pub(crate) fn for_3d(model: &'a Model, chosen: Option<&'a Finer>) -> Self {
        Self { keeps: chosen.is_some(), chosen, ..Self::new(model) }
    }

    /// For a plan's extent: what it builds kept across drawings, for the plan drawn next.
    pub(crate) fn kept(model: &'a Model) -> Self {
        Self { keeps: true, fine: None, ..Self::new(model) }
    }

    /// GEO-2c-2a: for a section's or an elevation's drawing that asks for `fine` ([`section_fine`]): what it shows built at
    /// that fineness, the rest at the default, and what it builds kept across drawings, as a plan's are. Its picture and its
    /// cut each make one, so each reads the same builds.
    pub(crate) fn for_section(model: &'a Model, fine: Option<SectionFine>) -> Self {
        Self { keeps: true, fine: fine.map(|(f, w)| (f, Shown::Section(w))), ..Self::new(model) }
    }

    /// For a plan drawn through `view`: what it shows built at the [`Fineness`] its scale asks for (GEO-2c), only what meets
    /// its window built at all, and what it builds kept across drawings (GEO-2g).
    pub(crate) fn for_view(model: &'a Model, view: &crate::render::View) -> Self {
        let fineness = Fineness::for_view(view.scale);
        // Every point within half the screen's diagonal of its middle, however the view is turned.
        let half = f64::from(view.width).hypot(f64::from(view.height)) / 2.0 / view.scale;
        let shown_window = [P2(view.cx - half, view.cy - half), P2(view.cx + half, view.cy + half)];
        let shown = fineness != Fineness::DEFAULT && shown_window.iter().all(|p| p.0.is_finite() && p.1.is_finite());
        #[cfg(test)]
        let shown = shown && !COARSE.with(std::cell::Cell::get);
        let window = window_of(view);
        #[cfg(test)]
        let window = window.filter(|_| !UNCULLED.with(std::cell::Cell::get));
        Self { fine: shown.then_some((fineness, Shown::Plan(shown_window))), window, keeps: true, ..Self::new(model) }
    }

    fn key(&self, c: &Component) -> Arc<Key> {
        Arc::new(self.model.shape_key(c))
    }

    /// What it found of `c`, a component of the model's: its key made once.
    fn seen(&mut self, c: &'a Component) -> &mut Seen {
        let model = self.model;
        self.seen.entry(std::ptr::from_ref(c) as usize).or_insert_with(|| {
            #[cfg(test)]
            KEYS.with(|k| k.set(k.get() + 1));
            Seen::new(Arc::new(model.shape_key(c)))
        })
    }

    /// GEO-2g-2: the model's components that may show in a floor plan of `level` whose cut plane and view depth are `range`,
    /// by id, from the model's index ([`index::Index`]): those near its window, and what is found of each kept for the
    /// drawing, so none of them has its key made again. Every component where the index can't be had.
    pub(crate) fn candidates(&mut self, level: crate::ids::Guid, range: (f64, f64)) -> std::collections::BTreeSet<Id> {
        let model = self.model;
        #[cfg(test)]
        let model_index = if UNINDEXED.with(std::cell::Cell::get) { None } else { index_of(model) };
        #[cfg(not(test))]
        let model_index = index_of(model);
        let Some(index) = model_index else {
            return model.elements.iter().filter(|(_, e)| matches!(e, crate::model::Element::Component(_))).map(|(id, _)| *id).collect();
        };
        let found = index.query(index::Query { window: self.window, range: Some(range), level });
        for &id in &found {
            let (Some(crate::model::Element::Component(c)), Some(e)) = (model.elements.get(id), index.get(id)) else { continue };
            let seen = self.seen.entry(std::ptr::from_ref(c) as usize).or_insert_with(|| Seen::new(Arc::clone(&e.key)));
            seen.placed.get_or_insert(e.forms);
            seen.lines.get_or_insert_with(|| Arc::clone(&e.local.lines));
            seen.reach.get_or_insert(e.lines);
            self.envelopes.entry(Arc::clone(&e.key)).or_insert(e.local.envelope);
        }
        found
    }

    /// Its build at `fineness` where one is at hand, here or kept from an earlier drawing: none built.
    fn known(&mut self, key: &Arc<Key>, fineness: Fineness) -> Option<Arc<Built>> {
        let k = (Arc::clone(key), fineness);
        if let Some(b) = self.local.get(&k) {
            return Some(Arc::clone(b));
        }
        if !(self.keeps || fineness != Fineness::DEFAULT) || self.missing.contains(&k) {
            return None;
        }
        match kept(self.model, &k) {
            Some(b) => {
                self.local.insert(k, Arc::clone(&b));
                Some(b)
            }
            None => {
                self.missing.insert(k);
                None
            }
        }
    }

    /// `c`'s build at `fineness`, `key` its key; where it can't be built that finely (more than the cutting may take), as
    /// always, the same build shared.
    fn local_at(&mut self, key: &Arc<Key>, c: &Component, fineness: Fineness) -> Arc<Built> {
        if let Some(b) = self.known(key, fineness) {
            return b;
        }
        // cp's review of #88: one whose curves are all within the fineness at the default is its default build, not built
        // again to find that out.
        if fineness != Fineness::DEFAULT {
            let default = self.local_at(key, c, Fineness::DEFAULT);
            if !fineness.changes(default.needs) {
                self.local.insert((Arc::clone(key), fineness), Arc::clone(&default));
                return default;
            }
        }
        let model = self.model;
        count(fineness, 1);
        let built = build(model, c, fineness);
        let built = self.finer(key, c, fineness, built);
        self.store(key, fineness, &built);
        built
    }

    /// `built`, `c`'s at `fineness`, as it is kept: its default build, shared, where it is too fine to cut (as always, and
    /// remembered as such) or comes to just what the default builds (no curve of it large enough to take more chords).
    fn finer(&mut self, key: &Arc<Key>, c: &Component, fineness: Fineness, built: Built) -> Arc<Built> {
        if fineness == Fineness::DEFAULT {
            return Arc::new(built);
        }
        if built.pieces.is_empty() {
            return self.local_at(key, c, Fineness::DEFAULT);
        }
        let default = self.local_at(key, c, Fineness::DEFAULT);
        if default.pieces == built.pieces { default } else { Arc::new(built) }
    }

    /// `built` as `key`'s at `fineness`, for this drawing and, kept, the next.
    fn store(&mut self, key: &Arc<Key>, fineness: Fineness, built: &Arc<Built>) {
        let k = (Arc::clone(key), fineness);
        self.missing.remove(&k);
        if self.keeps || fineness != Fineness::DEFAULT {
            keep(self.model, std::slice::from_ref(&(k.clone(), Arc::clone(built))));
        }
        self.local.insert(k, Arc::clone(built));
    }

    fn default_of(&mut self, c: &'a Component) -> Arc<Built> {
        let key = Arc::clone(&self.seen(c).key);
        self.local_at(&key, c, Fineness::DEFAULT)
    }

    /// Its build's box placed, in plan; none for a build of no triangles.
    fn placed_box(&self, c: &Component, local: [[f64; 3]; 2]) -> [P2; 2] {
        let placed = self.model.component_placement(c);
        let (mut a, mut b) = (P2(f64::INFINITY, f64::INFINITY), P2(f64::NEG_INFINITY, f64::NEG_INFINITY));
        for k in 0..8 {
            let p = placed.place(std::array::from_fn(|axis| local[(k >> axis) & 1][axis]));
            (a, b) = (P2(a.0.min(p[0]), a.1.min(p[1])), P2(b.0.max(p[0]), b.1.max(p[1])));
        }
        [a, b]
    }

    /// The fineness `c` is built at: the view's where it may reach into the view, or where its extent isn't known.
    fn fineness(&mut self, c: &'a Component) -> Fineness {
        if self.fine.is_none() {
            return Fineness::DEFAULT;
        }
        let default = self.default_of(c);
        self.fine_for(c, &default)
    }

    /// The fineness `c`, `default` its default build, is built at: the view's where that build's box, placed and widened by
    /// as far as a finer build may reach past it ([`crate::family::fineness::finer_reach`]: a section's, GEO-2c-2a; a plan's,
    /// GEO-2c-3), meets what the view shows. Its box as built at the default (which its heights are read from already): a
    /// family's own box isn't known for every kind of form, and one not known would be built finer wherever it stands.
    fn fine_for(&self, c: &Component, default: &Built) -> Fineness {
        let (Some((fineness, shown)), Some(local)) = (self.fine, default.bounds) else { return Fineness::DEFAULT };
        let local = crate::family::fineness::finer_reach(local);
        let inside = match shown {
            Shown::Plan(window) => meets(self.placed_box(c, local), window),
            Shown::Section(window) => {
                // Its eight corners placed in 3D, not `placed_box`'s box in plan: they go into the section's own frame.
                let placed = self.model.component_placement(c);
                window.meets((0..8).map(|k| placed.place(std::array::from_fn(|axis| local[(k >> axis) & 1][axis]))))
            }
        };
        if inside { fineness } else { Fineness::DEFAULT }
    }

    /// Its supported local form envelope ([`crate::family::Family::conservative_bounds`]), placed: none where it isn't
    /// known. Found once for a key, and kept across drawings with its builds.
    fn placed_envelope(&mut self, c: &'a Component) -> Option<[[f64; 3]; 2]> {
        if let Some(placed) = self.seen(c).placed {
            return placed;
        }
        let placed = self.find_placed_envelope(c);
        self.seen(c).placed = Some(placed);
        placed
    }

    fn find_placed_envelope(&mut self, c: &'a Component) -> Option<[[f64; 3]; 2]> {
        let key = Arc::clone(&self.seen(c).key);
        let local = match self.envelopes.get(&key) {
            Some(local) => *local,
            None => {
                let local = match self.keeps.then(|| kept_envelope(self.model, &key)).flatten() {
                    Some(local) => local,
                    None => {
                        let local = local_envelope(self.model, c);
                        if self.keeps {
                            keep_envelopes(self.model, std::slice::from_ref(&(Arc::clone(&key), local)));
                        }
                        local
                    }
                };
                self.envelopes.insert(key, local);
                local
            }
        };
        match crate::bounds::place_component(self.model, c, local?) {
            crate::bounds::Bounds::Box(bounds) => Some(bounds),
            _ => None,
        }
    }

    /// GEO-2g: whether `c`'s forms meet the plan's window: by its default build's box where that is at hand; else not where
    /// its envelope is known to miss the window; else by the box of its default build, built. A component of no geometry
    /// meets it (there is nothing of it to build). Its model lines are asked apart ([`Components::lines_in_window`], ec's
    /// review of #88): one whose lines alone reach the window draws them, and isn't built for them. Drawn finer, by its finer
    /// build too (GEO-2c-3, [`Components::finer_in_window`]). Its envelope holds every build of it, at any fineness.
    pub(crate) fn in_window(&mut self, c: &'a Component) -> bool {
        let Some(window) = self.window else { return true };
        if let Some(inside) = self.seen(c).inside {
            return inside;
        }
        let key = Arc::clone(&self.seen(c).key);
        let built = match self.known(&key, Fineness::DEFAULT) {
            Some(built) => Some(built),
            None => match self.placed_envelope(c) {
                Some([lo, hi]) if !meets([P2(lo[0], lo[1]), P2(hi[0], hi[1])], window) => None,
                _ => Some(self.local_at(&key, c, Fineness::DEFAULT)),
            },
        };
        let inside = built.is_some_and(|b| {
            b.bounds.is_none_or(|local| meets(self.placed_box(c, local), window) || self.finer_in_window(c, &key, &b, window))
        });
        self.seen(c).inside = Some(inside);
        inside
    }

    /// GEO-2c-3: the fineness the plan draws `c` at where that is finer than `default`, its default build, and builds it
    /// otherwise ([`Fineness::changes`]): none where it draws `default`.
    fn finer_than(&self, c: &Component, default: &Built) -> Option<Fineness> {
        let fineness = self.fine_for(c, default);
        fineness.changes(default.needs).then_some(fineness)
    }

    /// GEO-2c-3: whether `c`, `key` its key, whose default build `default` misses `window`, reaches into it drawn finer: a
    /// finer curve may reach past the default build's box, as far as [`crate::family::fineness::finer_reach`] says. Its finer
    /// build is found (built, where it isn't at hand) only where that reach meets the window.
    fn finer_in_window(&mut self, c: &'a Component, key: &Arc<Key>, default: &Built, window: [P2; 2]) -> bool {
        let (Some(fineness), Some(local)) = (self.finer_than(c, default), default.bounds) else { return false };
        if !meets(self.placed_box(c, crate::family::fineness::finer_reach(local)), window) {
            return false;
        }
        let finer = self.local_at(key, c, fineness);
        finer.bounds.is_some_and(|local| meets(self.placed_box(c, local), window))
    }

    /// Whether any of `c`'s model lines (FE-15), at any detail, or its adaptive family's curves made visible, meets the plan's
    /// window: a model line may reach far past its family's solids, and a plan draws it wherever it reaches. False for a
    /// family of none; true for every component of a plan with no window. Found without building, and without placing any
    /// where the index's box of them misses the window.
    pub(crate) fn lines_in_window(&mut self, c: &'a Component) -> bool {
        let Some(window) = self.window else { return true };
        if self.seen(c).reach.is_some_and(|reach| reach.is_none_or(|b| !meets(window, in_plan(b)))) {
            return false;
        }
        self.placed_lines(c).iter().any(|[a, b]| meets([P2(a[0].min(b[0]), a[1].min(b[1])), P2(a[0].max(b[0]), a[1].max(b[1]))], window))
    }

    /// Whether `c` has a model line, or a curve made visible, in the plan's window that may reach from a floor plan's view
    /// depth `depth` to its cut plane `cut` (each a hair past): one it may draw. None is placed where the index's box of them
    /// misses the window or the range.
    pub(crate) fn lines_reach(&mut self, c: &'a Component, cut: f64, depth: f64) -> bool {
        let window = self.window;
        let tol = crate::model::TOL;
        let out =
            |b: index::Box3| window.is_some_and(|w| !meets(w, in_plan(b))) || b[0][2] > cut + 2.0 * tol || b[1][2] < depth - 2.0 * tol;
        if self.seen(c).reach.is_some_and(|reach| reach.is_none_or(out)) {
            return false;
        }
        self.placed_lines(c).iter().any(|[a, b]| {
            let inside = window.is_none_or(|w| meets(w, [P2(a[0].min(b[0]), a[1].min(b[1])), P2(a[0].max(b[0]), a[1].max(b[1]))]));
            inside && a[2].min(b[2]) <= cut + tol && a[2].max(b[2]) >= depth - tol
        })
    }

    /// `c`'s model lines and its adaptive family's curves made visible, placed, as [`Model::component_model_line_parts`]
    /// places them: its model lines' ends in its family's axes found once a key (ec's review of #88), its curves taken where
    /// the store keeps them for its shape ([`Model::adaptive_curve_segments`]) and mirrored as it is, placed here.
    fn placed_lines(&mut self, c: &'a Component) -> Vec<index::Line> {
        let model = self.model;
        let Some(f) = model.families.get(&c.family) else { return Vec::new() };
        if !f.shows_lines() {
            return Vec::new();
        }
        let local = match &self.seen(c).lines {
            Some(l) => Arc::clone(l),
            None => {
                let key = Arc::clone(&self.seen(c).key);
                let l = Arc::clone(self.lines.entry(key).or_insert_with(|| Arc::new(index::local_lines(model, c))));
                self.seen(c).lines = Some(Arc::clone(&l));
                l
            }
        };
        let curves = self.visible_curves(c, f);
        let placed = model.component_placement(c);
        let flip = |p: [f64; 3]| [p[0], if c.mirrored { -p[1] } else { p[1] }, p[2]];
        #[cfg(test)]
        LINES_PLACED.with(|n| n.set(n.get() + local.len() + curves.len()));
        local
            .iter()
            .copied()
            .chain(curves.iter().map(|[a, b]| [flip(*a), flip(*b)]))
            .map(|[a, b]| [placed.place(a), placed.place(b)])
            .collect()
    }

    /// `c`'s adaptive family's curves made visible, `f` its family, in its axes, unmirrored: those the store keeps for its
    /// shape, else worked out and kept ([`Model::adaptive_curve_segments`]); looked for once a drawing.
    fn visible_curves(&mut self, c: &'a Component, f: &crate::family::Family) -> Curves {
        if let Some(curves) = &self.seen(c).curves {
            return Arc::clone(curves);
        }
        let key = Arc::clone(&self.seen(c).key);
        let curves = match f.values(&c.type_name, &c.params) {
            Ok(values) => self.model.adaptive_curve_segments_keyed(c, f, &values, || key),
            Err(_) => Arc::default(),
        };
        self.seen(c).curves = Some(Arc::clone(&curves));
        curves
    }

    /// GEO-2g: whether `c` may reach from a floor plan's view depth `depth` (exclusive) to under its cut plane `cut`: false
    /// only where its envelope, known without building it, lies wholly at or over the cut or wholly at or under the view
    /// depth. A component the plan sees only beyond its cut, under it and over the view depth, may.
    pub(crate) fn may_reach(&mut self, c: &'a Component, cut: f64, depth: f64) -> bool {
        let key = Arc::clone(&self.seen(c).key);
        if self.known(&key, Fineness::DEFAULT).is_some() {
            return true;
        }
        self.placed_envelope(c).is_none_or(|[lo, hi]| !(lo[2] >= cut || hi[2] <= depth))
    }

    /// GEO-2g: builds at once, on several threads ([`in_parallel`]), what a plan of `cs` will ask of them: the default build
    /// of each that meets the window (by its envelope, where known) and, with `range` (a floor plan's cut plane and view
    /// depth), that may reach into it; then the finer build of each of those the view shows (GEO-2c-3: or that may reach
    /// into the window or the range drawn finer, as far as a finer build may reach past its default box). What is kept from
    /// an earlier drawing isn't built again. They are put in the model's order, so the drawing doesn't depend on how many
    /// threads built them.
    pub(crate) fn prepare(&mut self, cs: &[&'a Component], range: Option<(f64, f64)>) {
        let mut jobs: Vec<(Arc<Key>, &'a Component)> = Vec::new();
        let mut queued = std::collections::HashSet::new();
        for &c in cs {
            let key = Arc::clone(&self.seen(c).key);
            if queued.contains(&key) || self.known(&key, Fineness::DEFAULT).is_some() {
                continue;
            }
            let reaches = range.is_none_or(|(cut, depth)| self.may_reach(c, cut, depth));
            let inside = self
                .window
                .is_none_or(|window| self.placed_envelope(c).is_none_or(|[lo, hi]| meets([P2(lo[0], lo[1]), P2(hi[0], hi[1])], window)));
            if reaches && inside {
                queued.insert(Arc::clone(&key));
                jobs.push((key, c));
            }
        }
        self.build_all(&jobs, Fineness::DEFAULT);
        let Some((fineness, _)) = self.fine else { return };
        let mut jobs: Vec<(Arc<Key>, &'a Component)> = Vec::new();
        queued.clear();
        for &c in cs {
            if !self.in_window(c) || self.fineness(c) == Fineness::DEFAULT {
                continue;
            }
            if let Some((cut, depth)) = range {
                let (bottom, top) = self.heights(c);
                if !(bottom < cut && top > depth) {
                    // GEO-2c-3: or within as far as a finer build may reach past them; `Components::finer_reaches` reads
                    // the heights of the one built here.
                    let default = self.default_of(c);
                    if !self.reach_heights(c, &default).is_some_and(|(bottom, top)| bottom < cut && top > depth) {
                        continue;
                    }
                }
            }
            let key = Arc::clone(&self.seen(c).key);
            // Its curves within the fineness at the default: drawn with its default build, nothing built.
            if self.known(&key, Fineness::DEFAULT).is_some_and(|d| !fineness.changes(d.needs)) {
                continue;
            }
            if !queued.contains(&key) && self.known(&key, fineness).is_none() {
                queued.insert(Arc::clone(&key));
                jobs.push((key, c));
            }
        }
        self.build_all(&jobs, fineness);
    }

    /// Each of `jobs` built at `fineness`, on several threads; a finer build too fine to cut as its default one.
    fn build_all(&mut self, jobs: &[(Arc<Key>, &'a Component)], fineness: Fineness) {
        if jobs.is_empty() {
            return;
        }
        let model = self.model;
        let built = in_parallel(jobs, |(_, c)| build(model, c, fineness));
        count(fineness, jobs.len());
        let mut kept = Vec::with_capacity(jobs.len());
        for ((key, c), built) in jobs.iter().zip(built) {
            let built = self.finer(key, c, fineness, built);
            let k = (Arc::clone(key), fineness);
            self.missing.remove(&k);
            self.local.insert(k.clone(), Arc::clone(&built));
            kept.push((k, built));
        }
        if self.keeps || fineness != Fineness::DEFAULT {
            keep(model, &kept);
        }
    }

    /// Supported local form envelopes, placed without building any triangles.
    pub(crate) fn envelope(&mut self, c: &Component, plain: &PlainEnvelopes) -> Option<[[f64; 3]; 2]> {
        let model = self.model;
        let local = match plain.get(&(c.family.as_str(), c.type_name.as_str())).filter(|_| c.params.is_empty()) {
            Some(local) => *local,
            None => *self.envelopes.entry(self.key(c)).or_insert_with(|| local_envelope(model, c)),
        };
        match crate::bounds::place_component(model, c, local?) {
            crate::bounds::Bounds::Box(bounds) => Some(bounds),
            _ => None,
        }
    }

    /// [`Components::heights`] of a component of the model's.
    pub(crate) fn heights_of(&mut self, c: &'a Component) -> (f64, f64) {
        // A component of an adaptive family is shaped by its points, its own or its family's test placement (and, a point
        // taking the project's axes, by its turn), so copies of one family and type with no values of their own may still
        // stand apart: its heights are its own build's, kept by its shape's key (`Model::placed_by_points`).
        // A tilted one (`tilt`, as IFC import places a proxy) reaches as far up and down as its corners where it is placed.
        if !c.params.is_empty() || c.host.is_some() || c.tilt.is_some() || self.model.placed_by_points(c) {
            return self.heights(c);
        }
        // Upright, its family's zero stands under its insertion point by the height of the family's origin, which a reference
        // plane square to z may raise: worked out as `Model::component_placement` puts it (`Placement::by_origin`), to the
        // bit, so a copy whose bottom is on a plan's cut plane is in or out of the plan as its build is.
        let key = (c.family.as_str(), c.type_name.as_str(), c.mirrored);
        let (lo, hi, raised) = match self.plain.get(&key) {
            Some(kept) => *kept,
            None => {
                let (lo, hi) = self.default_of(c).heights;
                let kept = (lo, hi, self.model.families.get(&c.family).map_or(0.0, |f| f.origin()[2]));
                self.plain.insert(key, kept);
                kept
            }
        };
        let zero = self.model.elevation(c.level) + c.offset - raised;
        (zero + lo, zero + hi)
    }

    /// `c`'s build at the default, for what doesn't come from the model's components.
    fn default_any(&mut self, c: &Component) -> Arc<Built> {
        let key = self.key(c);
        self.local_at(&key, c, Fineness::DEFAULT)
    }

    /// The points of its pieces' triangles, where it is placed, that may be the farthest any way: across (along any line
    /// in plan) or up. Those within a micron of the hull of all of them in plan, and the lowest and highest: the same
    /// points [`Components::pieces`] places, by the same sums, so the farthest of them any way is the farthest of every
    /// point of its pieces, to the last bit.
    pub(crate) fn extremes(&mut self, c: &Component) -> Vec<[f64; 3]> {
        let key = self.model.shape_key(c);
        let built = self.default_any(c);
        if !self.extremes.contains_key(&key) {
            let points: Vec<[f64; 3]> = built.pieces.iter().flat_map(|pc| pc.tris.iter().flatten().copied()).collect();
            let finite = |p: &[f64; 3]| p.iter().all(|v| v.is_finite());
            let hull = crate::geom::hull(points.iter().filter(|p| finite(p)).map(|p| P2(p[0], p[1])).collect());
            let near_hull = |q: P2| match hull.len() {
                0 => true,
                1 => hull.first().is_some_and(|h| h.dist(q) <= 1e-6),
                n => (0..n).any(|i| crate::geom::dist_to_segment(q, hull[i], hull[(i + 1) % n]) <= 1e-6),
            };
            // The lowest and highest, of those that aren't NaN, as `f64::min` and `f64::max` leave NaN out.
            let (low, high) =
                points.iter().filter(|p| !p[2].is_nan()).fold((None, None), |(lo, hi): (Option<[f64; 3]>, Option<[f64; 3]>), p| {
                    (Some(lo.filter(|l| l[2] <= p[2]).unwrap_or(*p)), Some(hi.filter(|h| h[2] >= p[2]).unwrap_or(*p)))
                });
            // And any point not of finite numbers: more points never change the farthest. Each place in plan once.
            let mut kept = crate::view3d::extremes(points.iter().copied().filter(|p| !finite(p) || near_hull(P2(p[0], p[1]))));
            kept.extend(low);
            kept.extend(high);
            self.extremes.insert(key.clone(), kept);
        }
        let placed = self.model.component_placement(c);
        if !placed.upright {
            // Tilted, the farthest points in plan aren't those of its own plan: every point is.
            return built.pieces.iter().flat_map(|pc| pc.tris.iter().flatten().map(|p| placed.place(*p))).collect();
        }
        self.extremes.get(&key).map(|v| v.iter().map(|p| placed.place(*p)).collect()).unwrap_or_default()
    }

    /// Its pieces' corners, each once ([`Components::corners`]).
    fn corners(&mut self, c: &Component) -> &[Vec<[f64; 3]>] {
        let key = self.model.shape_key(c);
        if !self.corners.contains_key(&key) {
            // Its heights and a tilted copy's outline stay the default build's, as every height does (GEO-2c).
            let corners = self
                .default_any(c)
                .pieces
                .iter()
                .map(|pc| {
                    let mut bits: Vec<[u64; 3]> = pc.tris.iter().flatten().map(|p| p.map(f64::to_bits)).collect();
                    bits.sort_unstable();
                    bits.dedup();
                    let mut points: Vec<[f64; 3]> = bits.into_iter().map(|b| b.map(f64::from_bits)).collect();
                    // Collected in place, it would keep room for every triangle's.
                    points.shrink_to_fit();
                    points
                })
                .collect();
            self.corners.insert(key.clone(), corners);
        }
        self.corners.get(&key).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn heights(&mut self, c: &'a Component) -> (f64, f64) {
        let placed = self.model.component_placement(c);
        if !placed.upright {
            // Tilted, its lowest and highest corners where it is placed, as [`Placement::piece`] finds them: no triangles
            // placed, no outline found.
            return self
                .corners(c)
                .iter()
                .flatten()
                .map(|p| placed.place(*p)[2])
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
        }
        let base = placed.origin[2];
        let (lo, hi) = self.default_of(c).heights;
        (base + lo, base + hi)
    }

    /// GEO-2c-3: whether `c`, drawn finer than its default build, reaches from a floor plan's view depth `depth` to under its
    /// cut plane `cut`, which its default build's heights ([`Components::heights`]) may not: a finer curve may rise past the
    /// default's top, or dip under its bottom, as far as [`crate::family::fineness::finer_reach`] says. By its finer build's
    /// own heights, found (built, where [`Components::prepare`] didn't) only where that reach meets the range. False where the
    /// plan draws `c`'s default build.
    pub(crate) fn finer_reaches(&mut self, c: &'a Component, cut: f64, depth: f64) -> bool {
        if self.fine.is_none() {
            return false;
        }
        let default = self.default_of(c);
        let Some(fineness) = self.finer_than(c, &default) else { return false };
        if !self.reach_heights(c, &default).is_some_and(|(bottom, top)| bottom < cut && top > depth) {
            return false;
        }
        let key = Arc::clone(&self.seen(c).key);
        let finer = self.local_at(&key, c, fineness);
        let (bottom, top) = self.heights_at(c, &finer);
        bottom < cut && top > depth
    }

    /// GEO-2c-3: the lowest and highest a finer build of `c` may reach, `default` its default build: that build's box widened by
    /// [`crate::family::fineness::finer_reach`], placed. None for a build of no triangles.
    fn reach_heights(&self, c: &Component, default: &Built) -> Option<(f64, f64)> {
        let local = crate::family::fineness::finer_reach(default.bounds?);
        let placed = self.model.component_placement(c);
        let z = (0..8).map(|k| placed.place(std::array::from_fn(|axis| local[(k >> axis) & 1][axis]))[2]);
        Some(z.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z))))
    }

    /// The lowest bottom and highest top of `built`, a build of `c`, where `c` is placed: as [`Components::heights`] finds
    /// its default build's.
    fn heights_at(&self, c: &Component, built: &Built) -> (f64, f64) {
        let placed = self.model.component_placement(c);
        if !placed.upright {
            let z = built.pieces.iter().flat_map(|p| p.tris.iter().flatten()).map(|p| placed.place(*p)[2]);
            return z.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
        }
        let base = placed.origin[2];
        (base + built.heights.0, base + built.heights.1)
    }

    /// The cached family shape stays independent of the project placement and its cutter occurrences.
    fn occurrence(&self, c: &Component, built: Arc<Built>) -> Arc<Built> {
        match crate::project_geometry::cut_pieces(self.model, c, &built.pieces) {
            Some(pieces) => Arc::new(Built::new(pieces, built.needs)),
            None => built,
        }
    }

    /// The build `c` is drawn with: at the fineness the view asks of it. Found once a drawing, for its outlines and its
    /// pieces alike.
    fn shown(&mut self, c: &'a Component) -> Arc<Built> {
        if let Some(b) = &self.seen(c).shown {
            return Arc::clone(b);
        }
        let fineness = self.fineness(c);
        let key = Arc::clone(&self.seen(c).key);
        let built = self.local_at(&key, c, fineness);
        let built = self.occurrence(c, built);
        self.seen(c).shown = Some(Arc::clone(&built));
        built
    }

    /// Its pieces' outlines in plan, as [`Components::pieces`] places them, without their triangles (upright).
    pub(crate) fn outlines(&mut self, c: &'a Component) -> Vec<P2> {
        let placed = self.model.component_placement(c);
        if !placed.upright {
            // Tilted, each piece's hull in plan of its corners placed, as [`Placement::piece`] finds it: a corner of several
            // triangles once, which the hull, dropping points it already has, comes to the same with.
            let outlines: Vec<P2> = self
                .corners(c)
                .iter()
                .flat_map(|points| {
                    let placed = points.iter().map(|p| placed.place(*p)).filter(|p| p.iter().all(|v| v.is_finite()));
                    crate::geom::hull(placed.map(|p| P2(p[0], p[1])).collect())
                })
                .collect();
            #[cfg(test)]
            assert_eq!(outlines, self.model.component_pieces(c).into_iter().flat_map(|p| p.outline).collect::<Vec<_>>());
            return outlines;
        }
        let outlines: Vec<P2> = self
            .shown(c)
            .pieces
            .iter()
            .flat_map(|pc| pc.outline.iter().map(|q| placed.place([q.0, q.1, 0.0])).map(|p| P2(p[0], p[1])))
            .collect();
        #[cfg(test)]
        if self.fine.is_none() {
            assert_eq!(outlines, self.model.component_pieces(c).into_iter().flat_map(|p| p.outline).collect::<Vec<_>>());
        }
        outlines
    }

    /// Its pieces' plan rings where it is placed: each outline and each hole, without triangles. A tilted component gives
    /// each piece's hull in plan; its holes, which no single projection can be trusted for, are left out. What a plan's
    /// snap is built from, so a family's corners and edges are where the plan draws them.
    pub(crate) fn plan_rings(&mut self, c: &Component) -> Vec<Vec<P2>> {
        let placed = self.model.component_placement(c);
        if !placed.upright {
            return self
                .corners(c)
                .iter()
                .filter_map(|points| {
                    let hull = crate::geom::hull(
                        points
                            .iter()
                            .map(|p| placed.place(*p))
                            .filter(|p| p.iter().all(|v| v.is_finite()))
                            .map(|p| P2(p[0], p[1]))
                            .collect(),
                    );
                    (!hull.is_empty()).then_some(hull)
                })
                .collect();
        }
        let mut rings = Vec::new();
        // The default build's, as its heights and a tilted copy's outline are (GEO-2c).
        let built = self.default_any(c);
        for piece in &built.pieces {
            for ring in std::iter::once(&piece.outline).chain(&piece.holes) {
                let placed_ring: Vec<P2> = ring
                    .iter()
                    .map(|q| {
                        let p = placed.place([q.0, q.1, 0.0]);
                        P2(p[0], p[1])
                    })
                    .filter(|q| q.0.is_finite() && q.1.is_finite())
                    .collect();
                if placed_ring.len() >= 2 {
                    rings.push(placed_ring);
                }
            }
        }
        rings
    }

    /// Its pieces where it is placed, as the 3D view draws them ([`crate::hosting::Placement::solid`]): no outline in plan.
    /// For a section's drawing (GEO-2c-2a), at the fineness it asks of `c`.
    pub(crate) fn solids(&mut self, c: &Component) -> Vec<Piece> {
        let placed = self.model.component_placement(c);
        self.drawn(c).pieces.iter().map(|pc| placed.solid(pc)).collect()
    }

    /// [`Components::solids`] of component `id`, `c`; for a 3D scene that names each one's fineness ([`Components::for_3d`],
    /// GEO-2c-2b), at the one it names.
    pub(crate) fn solids_of(&mut self, id: Id, c: &Component) -> Vec<Piece> {
        let Some(chosen) = self.chosen else { return self.solids(c) };
        let fineness = chosen.get(&id).copied().unwrap_or(Fineness::DEFAULT);
        let key = self.key(c);
        let placed = self.model.component_placement(c);
        let built = self.local_at(&key, c, fineness);
        self.occurrence(c, built).pieces.iter().map(|pc| placed.solid(pc)).collect()
    }

    /// GEO-2c-2b: `c`'s build at `fineness`, `key` its key: kept or built, and where it can't be built that finely, its
    /// default one.
    pub(crate) fn built(&mut self, key: &Arc<Key>, c: &Component, fineness: Fineness) -> Arc<Built> {
        self.local_at(key, c, fineness)
    }

    /// GEO-2c-2b: builds at once, on several threads, what of `jobs` (a component, its key and a fineness it is wanted at)
    /// isn't kept: each key's default build first, then each key at each fineness once.
    pub(crate) fn build_each(&mut self, jobs: &[(Arc<Key>, &'a Component, Fineness)]) {
        let mut queued = std::collections::HashSet::new();
        let mut defaults = Vec::new();
        let mut finer: BTreeMap<Fineness, Vec<(Arc<Key>, &'a Component)>> = BTreeMap::new();
        for (key, c, fineness) in jobs {
            if queued.insert((Arc::clone(key), Fineness::DEFAULT)) && self.known(key, Fineness::DEFAULT).is_none() {
                defaults.push((Arc::clone(key), *c));
            }
            if *fineness != Fineness::DEFAULT && queued.insert((Arc::clone(key), *fineness)) && self.known(key, *fineness).is_none() {
                finer.entry(*fineness).or_default().push((Arc::clone(key), *c));
            }
        }
        self.build_all(&defaults, Fineness::DEFAULT);
        for (fineness, jobs) in finer {
            self.build_all(&jobs, fineness);
        }
    }

    /// The build `c` is drawn with, of a component that may not be the model's own: its default one, or where it meets what
    /// the view shows and a finer build may differ from that ([`Fineness::changes`]), at the view's fineness.
    fn drawn(&mut self, c: &Component) -> Arc<Built> {
        let key = self.key(c);
        let default = self.local_at(&key, c, Fineness::DEFAULT);
        let built = match self.fine_for(c, &default) {
            fineness if fineness.changes(default.needs) => self.local_at(&key, c, fineness),
            _ => default,
        };
        self.occurrence(c, built)
    }

    /// What a plan draws of its pieces where it is placed: upright, each piece's outline, holes, heights and what says how it
    /// is drawn, as [`Components::pieces`] places them, but none of its triangles, which a plan doesn't draw (GEO-2g-2);
    /// tilted, its pieces, whose outlines are found from their triangles.
    pub(crate) fn plan_pieces(&mut self, c: &'a Component) -> Vec<Piece> {
        let placed = self.model.component_placement(c);
        if !placed.upright || !c.void_cuts.is_empty() {
            return self.pieces(c);
        }
        let flat = |q: &P2| {
            let p = placed.place([q.0, q.1, 0.0]);
            P2(p[0], p[1])
        };
        let base = placed.origin[2];
        let pieces: Vec<Piece> = self
            .shown(c)
            .pieces
            .iter()
            .map(|pc| Piece {
                tris: Vec::new(),
                caps: pc.caps,
                outline: pc.outline.iter().map(flat).collect(),
                holes: pc.holes.iter().map(|h| h.iter().map(flat).collect()).collect(),
                bottom: base + pc.bottom,
                top: base + pc.top,
                material: pc.material.clone(),
                round: pc.round,
                vis: pc.vis,
                nested: pc.nested.clone(),
                faces: Vec::new(),
                keys: Vec::new(),
                paint: Vec::new(),
                form: pc.form,
                path: pc.path.clone(),
            })
            .collect();
        #[cfg(test)]
        for (a, b) in pieces.iter().zip(self.pieces(c)) {
            assert!(
                a.outline == b.outline
                    && a.holes == b.holes
                    && (a.bottom, a.top) == (b.bottom, b.top)
                    && a.vis == b.vis
                    && a.nested == b.nested
            );
        }
        pieces
    }

    /// FE-16c-2: its faces that face up ([`UpFace`]), each piece's as [`Components::plan_pieces`] numbers them: upright, its
    /// build's in its family's axes, found once a build and kept with it, with the placement that puts them in the model;
    /// tilted, found from its pieces placed.
    pub(crate) fn plan_up_faces(&mut self, c: &'a Component) -> Tops {
        let placed = self.model.component_placement(c);
        if !placed.upright {
            return Tops::Placed(up_faces(&self.pieces(c)));
        }
        Tops::Local(self.shown(c), placed)
    }

    pub(crate) fn pieces(&mut self, c: &'a Component) -> Vec<Piece> {
        let placed = self.model.component_placement(c);
        self.shown(c).pieces.iter().map(|pc| placed.piece(pc)).collect()
    }
}

/// `c`'s local pieces at `fineness`, whatever the fineness of the thread it is built on.
fn build(model: &Model, c: &Component, fineness: Fineness) -> Built {
    #[cfg(test)]
    if c.params.values().any(|v| v.as_f64() == Some(PANIC_PROBE)) {
        panic!("a probe's build panicked: W {}", c.params.get("W").map_or(String::new(), |w| w.to_string()));
    }
    let (pieces, needs) = crate::family::fineness::recording(|| fineness.scoped(|| model.component_family_pieces(c)));
    Built::new(pieces, needs)
}

/// GEO-2g: the plan's own workers, as many as the 3D view's and apart from them, so a plan built while a 3D view renders
/// neither waits for it nor nests in it.
fn plan_pool() -> Option<&'static rayon::ThreadPool> {
    static POOL: std::sync::OnceLock<Option<rayon::ThreadPool>> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let n = std::thread::available_parallelism().map_or(1, usize::from).saturating_sub(1).clamp(1, 8);
        rayon::ThreadPoolBuilder::new().num_threads(n).thread_name(|n| format!("bimcraft-plan-{n}")).build().ok()
    })
    .as_ref()
}

/// `f` of each of `jobs`, in their order, on the plan's workers when there are several of each. A panic in one comes back
/// out of this as it would have from the loop.
fn in_parallel<J: Sync, T: Send>(jobs: &[J], f: impl Fn(&J) -> T + Sync + Send) -> Vec<T> {
    #[cfg(test)]
    {
        use rayon::prelude::*;
        let threads = Mutex::new(std::collections::HashSet::new());
        let g = |j: &J| {
            if let Ok(mut t) = threads.lock() {
                t.insert(std::thread::current().id());
            }
            f(j)
        };
        let out = match TEST_POOL.with(|p| p.borrow().clone()) {
            Some(Some(pool)) => in_order(pool.install(|| jobs.par_iter().map(|j| caught(&g, j)).collect())),
            Some(None) => jobs.iter().map(&g).collect(),
            None => on_workers(jobs, g),
        };
        let n = threads.lock().map_or(0, |t| t.len());
        BUILD_THREADS.with(|b| b.set(b.get().max(n)));
        out
    }
    #[cfg(not(test))]
    on_workers(jobs, f)
}

fn on_workers<J: Sync, T: Send>(jobs: &[J], f: impl Fn(&J) -> T + Sync + Send) -> Vec<T> {
    use rayon::prelude::*;
    match plan_pool() {
        Some(pool) if jobs.len() > 1 && pool.current_num_threads() > 1 => {
            in_order(pool.install(|| jobs.par_iter().map(|j| caught(&f, j)).collect()))
        }
        _ => jobs.iter().map(f).collect(),
    }
}

/// `f` of `j`, a panic in it caught.
fn caught<J, T>(f: &(impl Fn(&J) -> T + Sync), j: &J) -> std::thread::Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(j)))
}

/// What each job came to, in their order; where any panicked, the first of them in that order panics again, as the loop on
/// one thread would have (ec's review of #88).
fn in_order<T>(results: Vec<std::thread::Result<T>>) -> Vec<T> {
    let mut out = Vec::with_capacity(results.len());
    for r in results {
        match r {
            Ok(v) => out.push(v),
            Err(payload) => std::panic::resume_unwind(payload),
        }
    }
    out
}

/// `n` builds at `fineness`, counted on this thread.
fn count(fineness: Fineness, n: usize) {
    #[cfg(test)]
    if fineness == Fineness::DEFAULT {
        DEFAULT_BUILDS.with(|b| b.set(b.get() + n));
    } else {
        FINE_BUILDS.with(|b| b.set(b.get() + n));
    }
    #[cfg(not(test))]
    let _ = (fineness, n);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Session;
    use serde_json::json;

    #[test]
    fn repeated_components_keep_their_placement_mirroring_and_instance_parameters() {
        let mut s = Session::new();
        s.execute(
            "family",
            &json!({"name": "Probe", "parameters": [{"name": "Height", "instance": true, "value": 750}],
            "types": {"A": {}}, "forms": [{"profile": [[0,0],[800,0],[800,400],[0,400]], "to": "Height"}]}),
        )
        .unwrap();
        for (angle, mirrored, params) in
            [(0, false, json!({})), (45, false, json!({})), (90, true, json!({})), (180, false, json!({"Height": 1200}))]
        {
            s.execute(
                "component",
                &json!({"family":"Probe", "at":[angle*10,1000], "angle": angle,
                "offset": 100, "mirrored":mirrored, "params": params}),
            )
            .unwrap();
        }
        let first = s.model.elements.iter().find(|(_, e)| matches!(e, crate::model::Element::Component(_))).map(|(id, _)| *id).unwrap();
        s.execute("material", &json!({"name": "Test paint", "color": [90, 120, 150]})).unwrap();
        s.execute("paint", &json!({"id": first, "face": "all", "material": "Test paint"})).unwrap();
        let mut cache = Components::new(&s.model);
        for _ in 0..2 {
            for e in s.model.elements.values() {
                if let crate::model::Element::Component(c) = e {
                    let a = s.model.component_pieces(c);
                    let b = cache.pieces(c);
                    assert_eq!(a, b);
                    let heights = a.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.bottom), hi.max(p.top)));
                    assert_eq!(cache.heights(c), heights);
                }
            }
        }
        let shared = SharedComponents::new(&s.model, None, &|| false).unwrap();
        assert_eq!(shared.shapes.len(), 3);
        assert_eq!(shared.instances.len(), 4);
        for instance in &shared.instances {
            let Some(crate::model::Element::Component(c)) = s.model.elements.get(instance.owner) else { panic!("component") };
            let placed = s.model.component_pieces(c);
            let local = &shared.shapes[instance.shape].pieces;
            let bounds = instance.bounds(shared.bounds[instance.shape].unwrap());
            assert_eq!(placed.len(), local.len());
            for (p, shape) in placed.iter().zip(local) {
                assert_eq!(p.tris, shape.tris.iter().map(|t| t.map(|q| instance.place(q))).collect::<Vec<_>>());
                for (world, local) in p.tris.iter().zip(&shape.tris) {
                    for point in world {
                        for axis in 0..3 {
                            assert!(point[axis] >= bounds[0][axis] - 1e-9 && point[axis] <= bounds[1][axis] + 1e-9);
                        }
                    }
                    let normal = |[a, b, c]: &[[f64; 3]; 3]| {
                        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                        [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
                    };
                    let expected = instance.normal(normal(local));
                    let actual = crate::view3d::unit(normal(world));
                    for axis in 0..3 {
                        assert!((actual[axis] - expected[axis]).abs() <= expected[axis].abs().max(1.0) * 1e-9);
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "measures the large tower fixture"]
    fn shared_component_shape_count_in_the_ten_storey_tower() {
        let model = crate::sample::tower::annotated(crate::sample::tower::Plate::REFERENCE, 10).unwrap();
        let shared = SharedComponents::new(&model, None, &|| false).unwrap();
        let tris = |shape: &Arc<Built>| shape.pieces.iter().map(|p| p.tris.len()).sum::<usize>();
        let unique = shared.shapes.iter().map(&tris).sum::<usize>();
        let placed = shared.instances.iter().map(|i| tris(&shared.shapes[i.shape])).sum::<usize>();
        eprintln!(
            "{} instances, {} shapes, {} placed triangles, {} unique triangles",
            shared.instances.len(),
            shared.shapes.len(),
            placed,
            unique
        );
        assert!(placed > unique * 10);
    }

    #[test]
    fn copies_differing_only_in_values_their_family_doesnt_read_share_one_shape_in_the_plan_and_the_check() {
        let mut s = Session::new();
        s.execute(
            "family",
            &json!({"name": "Probe", "parameters": [{"name": "Height", "instance": true, "value": 750}],
            "types": {"A": {}}, "forms": [{"profile": [[0,0],[800,0],[800,400],[0,400]], "to": "Height"}]}),
        )
        .unwrap();
        for k in 0..6 {
            s.execute("component", &json!({"family": "Probe", "at": [k * 1000, 0]})).unwrap();
        }
        s.execute("component", &json!({"family": "Probe", "at": [0, 5000], "params": {"Height": 1200}})).unwrap();
        let ids: Vec<_> = s
            .model
            .elements
            .iter()
            .filter(|(_, e)| matches!(e, crate::model::Element::Component(c) if c.params.is_empty()))
            .map(|(id, _)| *id)
            .collect();
        s.execute("material", &json!({"name": "Test paint", "color": [90, 120, 150]})).unwrap();
        s.execute("paint", &json!({"id": ids[0], "face": "all", "material": "Test paint"})).unwrap();
        // And each of the six its own value of a project's parameter: a bolt's name, as an IFC's copies bring.
        s.execute("parameter", &json!({"name": "Bolt Name", "kind": "text", "categories": ["component"]})).unwrap();
        for (k, id) in ids.iter().enumerate() {
            s.execute("modify", &json!({"id": id, "params": {"Bolt Name": format!("BOLTM{k}")}})).unwrap();
        }
        let model = &*s.model;
        let distinct: std::collections::BTreeSet<String> = ids
            .iter()
            .filter_map(|id| match model.elements.get(*id) {
                Some(crate::model::Element::Component(c)) => Some(serde_json::to_string(&c.params).unwrap()),
                _ => None,
            })
            .collect();
        assert_eq!(distinct.len(), 6);
        let mut cache = Components::new(model);
        for e in model.elements.values() {
            if let crate::model::Element::Component(c) = e {
                assert_eq!(cache.pieces(c), model.component_pieces(c));
            }
        }
        // Two shapes, as the 3D view has: the six alike, and the taller one.
        assert_eq!(cache.local.len(), 2);
        assert_eq!(SharedComponents::new(model, None, &|| false).unwrap().shapes.len(), 2);
        // The check builds each shape once by the same key: two of them.
        let keys: std::collections::BTreeSet<Key> = model
            .elements
            .values()
            .filter_map(|e| match e {
                crate::model::Element::Component(c) => Some(model.shape_key(c)),
                _ => None,
            })
            .collect();
        assert_eq!(keys.len(), 2);
        model.check().unwrap();
    }

    #[test]
    fn a_tilted_components_heights_and_outline_in_the_plan_are_those_of_its_placed_pieces() {
        let mut s = Session::new();
        s.execute(
            "family",
            &json!({"name": "Probe", "types": {"A": {}},
            "forms": [{"profile": [[0,0],[800,0],[800,400],[0,400]], "to": 300}, {"circle": {"centre": [400, 200], "radius": 90}, "from": 300, "to": 900}]}),
        )
        .unwrap();
        for k in 0..4 {
            s.execute("component", &json!({"family": "Probe", "at": [k * 2000, 500], "angle": 30 * k, "mirrored": k == 3})).unwrap();
        }
        let mut model = (*s.model).clone();
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let tilts = [
            [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]],
            [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
            [[h, 0.0, h], [-h, 0.0, h]],
            [[0.6, 0.8, 0.0], [0.0, 0.0, -1.0]],
        ];
        let ids: Vec<_> =
            model.elements.iter().filter(|(_, e)| matches!(e, crate::model::Element::Component(_))).map(|(id, _)| *id).collect();
        for (id, tilt) in ids.iter().zip(tilts) {
            if let Some(crate::model::Element::Component(c)) = model.elements.get_mut(*id) {
                c.tilt = Some(tilt);
            }
        }
        model.check().unwrap();
        let mut cache = Components::new(&model);
        for _ in 0..2 {
            for id in &ids {
                let Some(crate::model::Element::Component(c)) = model.elements.get(*id) else { panic!("component") };
                assert!(!model.component_placement(c).upright);
                let placed = model.component_pieces(c);
                let heights = placed.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.bottom), hi.max(p.top)));
                assert_eq!(cache.heights(c), heights);
                assert_eq!(cache.outlines(c), placed.iter().flat_map(|p| p.outline.clone()).collect::<Vec<_>>());
            }
        }
    }

    /// ec's review of #84: a build too fine to cut is its default build, shared, not a copy of it.
    #[test]
    fn a_build_too_fine_to_cut_shares_its_default_build() {
        let mut s = Session::new();
        let mut forms = vec![json!({"sketch": [{"centre": [0, 0], "radius": 20000}], "from": 0, "to": 3000})];
        for x in [-10000, 10000] {
            forms.push(json!({"sketch": [{"centre": [x, 0], "radius": 6000}], "from": 1000, "to": 4000, "void": true}));
        }
        s.execute("family", &json!({"name": "Round", "category": "generic", "types": {"T": {}}, "forms": forms})).unwrap();
        s.execute("component", &json!({"family": "Round", "at": [0, 0]})).unwrap();
        let Some(crate::model::Element::Component(c)) =
            s.model.elements.values().find(|e| matches!(e, crate::model::Element::Component(_)))
        else {
            panic!("a component")
        };
        let view = crate::render::View { angle: 0.0, scale: 2.0, cx: 20_000.0, cy: 0.0, width: 1000, height: 800 };
        let mut cache = Components::for_view(&s.model, &view);
        cache.pieces(c);
        let at = |f: bool| cache.local.iter().find(|((_, k), _)| (*k != Fineness::DEFAULT) == f).map(|(_, b)| Arc::clone(b)).unwrap();
        assert!(Arc::ptr_eq(&at(true), &at(false)));
    }

    #[test]
    fn a_components_solids_for_the_3d_view_are_its_placed_pieces_without_their_outline() {
        let mut s = Session::new();
        s.execute(
            "family",
            &json!({"name": "Probe", "types": {"A": {}},
            "forms": [{"profile": [[0,0],[800,0],[800,400],[0,400]], "to": 300}, {"circle": {"centre": [400, 200], "radius": 90}, "from": 300, "to": 900}]}),
        )
        .unwrap();
        for k in 0..4 {
            s.execute("component", &json!({"family": "Probe", "at": [k * 2000, 500], "angle": 30 * k, "mirrored": k == 3})).unwrap();
        }
        let mut model = (*s.model).clone();
        let ids: Vec<_> =
            model.elements.iter().filter(|(_, e)| matches!(e, crate::model::Element::Component(_))).map(|(id, _)| *id).collect();
        // Two lying, two upright.
        for (id, tilt) in ids.iter().zip([[[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]], [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]]]) {
            if let Some(crate::model::Element::Component(c)) = model.elements.get_mut(*id) {
                c.tilt = Some(tilt);
            }
        }
        model.check().unwrap();
        let mut cache = Components::new(&model);
        for id in &ids {
            let Some(crate::model::Element::Component(c)) = model.elements.get(*id) else { panic!("component") };
            let placed = model.component_pieces(c);
            let solids = cache.solids(c);
            assert_eq!(solids.len(), placed.len());
            for (a, b) in solids.iter().zip(&placed) {
                assert_eq!((&a.tris, &a.caps, a.round, &a.vis, &a.material), (&b.tris, &b.caps, b.round, &b.vis, &b.material));
            }
        }
    }
}

/// GEO-2c and GEO-2g: what plans built, kept across drawings so a plan drawn again (a pan, a selection, an edit elsewhere)
/// builds again only what changed. Each generation is of one allocation of a model's families, which any edit of a family
/// replaces: a component's local pieces are its family's at its key, so an edit of a component makes a new key and an edit of
/// a family a new generation. No more than [`GENERATIONS`] generations, those of models gone going at the next keep. Two
/// tiers, each with a budget of its own, the least lately used of a tier going first: the default builds, which a plan reads
/// every component's heights and box from ([`DEFAULT_BUDGET`]), and the finer ones it draws what it shows with ([`BUDGET`]),
/// so a zoom in never pushes out what every drawing needs. And each key's envelope, which a plan leaves out what is far from
/// its window by without building it.
struct Kept {
    families: crate::shared::Identity<BTreeMap<String, crate::family::Family>>,
    shapes: HashMap<(Arc<Key>, Fineness), Shape>,
    /// The finenesses of each key's finer builds kept: what a default build gone may have shared.
    finer: HashMap<Arc<Key>, Vec<Fineness>>,
    envelopes: HashMap<Arc<Key>, Option<[[f64; 3]; 2]>>,
    /// Each key's adaptive curves made visible, in its own axes, unmirrored ([`Model::adaptive_curve_segments`]), and about how
    /// many bytes they and their keys take in all.
    curves: HashMap<Arc<Key>, Curves>,
    curve_bytes: usize,
    /// GEO-2g-2: what a plan reads of each component of a model of these families before building any, and where each
    /// stands ([`index::Index`]), behind a lock of its own ([`IndexSlot`]).
    index: Arc<IndexSlot>,
    used: u64,
}

impl Kept {
    fn new(families: crate::shared::Identity<BTreeMap<String, crate::family::Family>>, used: u64) -> Self {
        Kept {
            families,
            shapes: HashMap::new(),
            finer: HashMap::new(),
            envelopes: HashMap::new(),
            curves: HashMap::new(),
            curve_bytes: 0,
            index: Arc::default(),
            used,
        }
    }

    /// ec's review of #88: the default builds `gone` no longer kept, the finer builds of their keys that shared them charged
    /// what they take, since they now keep them alive on their own. Once an eviction pass, each key's finer builds looked up
    /// by key, not found among all the generation's. The bytes that adds.
    fn unshare(&mut self, gone: &[Gone]) -> usize {
        count_unshare(0);
        let mut added = 0;
        for (key, built) in gone {
            for fineness in self.finer.get(key).into_iter().flatten() {
                count_unshare(1);
                let Some(shape) = self.shapes.get_mut(&(Arc::clone(key), *fineness)) else { continue };
                if Arc::ptr_eq(&shape.built, built) {
                    let extra = shape.built.extra();
                    let full = estimate(&shape.built.pieces) + extra;
                    added += full.saturating_sub(shape.bytes);
                    shape.bytes = shape.bytes.max(full);
                    shape.extra = extra;
                }
            }
        }
        added
    }

    /// `key`'s finer build at `fineness` gone.
    fn forget_finer(&mut self, key: &Arc<Key>, fineness: Fineness) {
        if let Some(list) = self.finer.get_mut(key) {
            list.retain(|f| *f != fineness);
            if list.is_empty() {
                self.finer.remove(key);
            }
        }
    }
}

/// An unsharing pass (`looked` 0) or a finer build looked at in one, counted on this thread.
fn count_unshare(looked: usize) {
    #[cfg(test)]
    UNSHARES.with(|u| {
        let (passes, looks) = u.get();
        u.set(if looked == 0 { (passes + 1, looks) } else { (passes, looks + looked) })
    });
    #[cfg(not(test))]
    let _ = looked;
}

/// A shape kept: its build, about how many bytes it takes, and when it was last used.
struct Shape {
    built: Arc<Built>,
    bytes: usize,
    used: u64,
    /// What of `bytes` is its build's [`Built::extra`], as last charged.
    extra: usize,
}

/// A default build gone from the store, with its key.
type Gone = (Arc<Key>, Arc<Built>);

/// A build to keep: its key and fineness, and itself.
type Keeping = ((Arc<Key>, Fineness), Arc<Built>);

/// A key's local envelope; none where it isn't known.
type Envelope = Option<[[f64; 3]; 2]>;

/// A key's adaptive curves made visible, their segments in its own axes ([`Model::adaptive_curve_segments`]).
type Curves = Arc<Vec<[[f64; 3]; 2]>>;

const GENERATIONS: usize = 4;
/// The finer builds' budget (GEO-2c).
pub(crate) const BUDGET: usize = 256 << 20;
/// The default builds' budget (GEO-2g): 10,000 of GEO-2f's facade panels take some 240 MB (about 24 KB each).
const DEFAULT_BUDGET: usize = 384 << 20;
/// The most envelopes a generation keeps, some 40 MB; past them it starts again.
const ENVELOPES: usize = 1 << 18;
/// The most bytes of adaptive curves made visible a generation keeps, with their keys, 64 MB; past them it starts again.
const CURVE_BYTES: usize = 64 << 20;

/// The generations kept, a clock that marks each use, and the bytes each tier holds, counted as shapes come and go.
struct Store {
    generations: Vec<Kept>,
    clock: u64,
    bytes: [usize; 2],
}

/// The tier a build at `fineness` is kept in: 0 the default's, 1 the finer.
fn tier(fineness: Fineness) -> usize {
    usize::from(fineness != Fineness::DEFAULT)
}

fn budgets() -> [usize; 2] {
    #[cfg(test)]
    if let Some(b) = BUDGETS.with(std::cell::Cell::get) {
        return b;
    }
    [DEFAULT_BUDGET, BUDGET]
}

impl Store {
    const fn new() -> Self {
        Store { generations: Vec::new(), clock: 0, bytes: [0, 0] }
    }

    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// The generations of models gone (closed, or a family editor's drag a step behind): nothing can ask for them again.
    fn prune(&mut self) {
        let bytes = &mut self.bytes;
        self.generations.retain(|g| {
            let alive = g.families.alive();
            if !alive {
                for shape in g.shapes.iter() {
                    bytes[tier(shape.0.1)] -= shape.1.bytes;
                }
            }
            alive
        });
    }

    /// Where `model`'s generation is, made if it isn't, the least lately used going if there are too many.
    fn generation(&mut self, model: &Model, now: u64) -> usize {
        if let Some(i) = self.generations.iter().position(|g| g.families.is_of(&model.families)) {
            self.generations[i].used = now;
            return i;
        }
        if self.generations.len() >= GENERATIONS
            && let Some(oldest) = (0..self.generations.len()).min_by_key(|i| self.generations[*i].used)
        {
            let gone = self.generations.swap_remove(oldest);
            for ((_, fineness), shape) in gone.shapes {
                self.bytes[tier(fineness)] -= shape.bytes;
            }
        }
        self.generations.push(Kept::new(model.families.identity(), now));
        self.generations.len() - 1
    }

    /// Each shape charged what its build has come to keep beside its pieces since it was last ([`Built::extra`]): a finer
    /// build its default one shares, as it is, takes no more than its place.
    fn charge_grown(&mut self) {
        let bytes = &mut self.bytes;
        for g in &mut self.generations {
            let shared: std::collections::HashSet<(Arc<Key>, Fineness)> = g
                .shapes
                .iter()
                .filter(|(k, s)| {
                    k.1 != Fineness::DEFAULT
                        && g.shapes.get(&(Arc::clone(&k.0), Fineness::DEFAULT)).is_some_and(|d| Arc::ptr_eq(&d.built, &s.built))
                })
                .map(|(k, _)| k.clone())
                .collect();
            for (k, shape) in g.shapes.iter_mut() {
                let now = shape.built.extra();
                if now == shape.extra || shared.contains(k) {
                    continue;
                }
                let t = &mut bytes[tier(k.1)];
                *t = t.saturating_sub(shape.extra) + now;
                shape.bytes = shape.bytes.saturating_sub(shape.extra) + now;
                shape.extra = now;
            }
        }
    }

    /// Over a tier's budget: its least lately used shapes go, of every generation, until a quarter of it is free.
    fn evict(&mut self) {
        let budgets = budgets();
        for t in 0..2 {
            if self.bytes[t] <= budgets[t] {
                continue;
            }
            let mut by_use: Vec<(u64, usize, (Arc<Key>, Fineness))> = self
                .generations
                .iter()
                .enumerate()
                .flat_map(|(i, g)| g.shapes.iter().filter(|(k, _)| tier(k.1) == t).map(move |(k, s)| (s.used, i, k.clone())))
                .collect();
            by_use.sort_by_key(|(u, ..)| *u);
            // The default builds gone, by generation: their finer builds unshared once the pass is over.
            let mut gone: BTreeMap<usize, Vec<Gone>> = BTreeMap::new();
            for (_, i, k) in by_use {
                if self.bytes[t] <= budgets[t] / 4 * 3 {
                    break;
                }
                if let Some(g) = self.generations.get_mut(i)
                    && let Some(s) = g.shapes.remove(&k)
                {
                    self.bytes[t] -= s.bytes;
                    if k.1 == Fineness::DEFAULT {
                        gone.entry(i).or_default().push((k.0, s.built));
                    } else {
                        g.forget_finer(&k.0, k.1);
                    }
                }
            }
            for (i, gone) in gone {
                if let Some(g) = self.generations.get_mut(i) {
                    self.bytes[1] += g.unshare(&gone);
                }
            }
        }
    }
}

#[cfg(not(test))]
static KEPT: Mutex<Store> = Mutex::new(Store::new());

// Tests keep their own, each on its thread, so one test's drawings never push out another's.
#[cfg(test)]
thread_local! {
    static KEPT: std::cell::RefCell<Store> = const { std::cell::RefCell::new(Store::new()) };
}

/// `f` of the store; none where it can't be had (a thread that panicked holding it).
fn with_store<R>(f: impl FnOnce(&mut Store) -> R) -> Option<R> {
    #[cfg(not(test))]
    {
        KEPT.lock().ok().map(|mut s| f(&mut s))
    }
    #[cfg(test)]
    {
        KEPT.with(|k| k.try_borrow_mut().ok().map(|mut s| f(&mut s)))
    }
}

fn kept(model: &Model, key: &(Arc<Key>, Fineness)) -> Option<Arc<Built>> {
    with_store(|s| {
        let now = s.tick();
        let g = s.generations.iter_mut().find(|g| g.families.is_of(&model.families))?;
        g.used = now;
        let shape = g.shapes.get_mut(key)?;
        shape.used = now;
        Some(Arc::clone(&shape.built))
    })
    .flatten()
}

fn keep(model: &Model, shapes: &[Keeping]) {
    with_store(|s| {
        let now = s.tick();
        s.prune();
        let i = s.generation(model, now);
        for (key, built) in shapes {
            // A finer build that is its default one, shared, takes no more than its place.
            let shared = key.1 != Fineness::DEFAULT
                && s.generations[i].shapes.get(&(Arc::clone(&key.0), Fineness::DEFAULT)).is_some_and(|d| Arc::ptr_eq(&d.built, built));
            let extra = if shared { 0 } else { built.extra() };
            let bytes = if shared { std::mem::size_of::<Shape>() } else { estimate(&built.pieces) + extra };
            let g = &mut s.generations[i];
            match g.shapes.insert(key.clone(), Shape { built: Arc::clone(built), bytes, used: now, extra }) {
                Some(was) => {
                    s.bytes[tier(key.1)] -= was.bytes;
                    if key.1 == Fineness::DEFAULT && !Arc::ptr_eq(&was.built, built) {
                        s.bytes[1] += g.unshare(&[(Arc::clone(&key.0), was.built)]);
                    }
                }
                None if key.1 != Fineness::DEFAULT => g.finer.entry(Arc::clone(&key.0)).or_default().push(key.1),
                None => {}
            }
            s.bytes[tier(key.1)] += bytes;
        }
        if take_grown() {
            s.charge_grown();
        }
        s.evict();
    });
}

/// FE-16c-2: what builds have come to keep beside their pieces since the store last charged it, charged, and the store kept
/// within its budget: once a drawing, as its [`Components`] goes, and as builds are kept. Nothing where nothing grew.
fn settle_grown() {
    if take_grown() {
        with_store(|s| {
            s.charge_grown();
            s.evict();
        });
    }
}

#[cfg(not(test))]
static GROWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
thread_local! {
    static GROWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// That a build has come to keep more, or less, beside its pieces.
fn mark_grown() {
    #[cfg(not(test))]
    GROWN.store(true, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    GROWN.with(|g| g.set(true));
}

/// Whether a build has, since this was last asked.
fn take_grown() -> bool {
    #[cfg(not(test))]
    {
        GROWN.swap(false, std::sync::atomic::Ordering::Relaxed)
    }
    #[cfg(test)]
    {
        GROWN.with(|g| g.replace(false))
    }
}

/// GEO-2g-2: the index of `model`'s components, brought up to it: kept with its families' generation, so a drawing after
/// an edit finds again only what changed. None where the store can't be had.
fn index_of(model: &Model) -> Option<Arc<index::Index>> {
    let slot = with_store(|s| {
        let now = s.tick();
        s.prune();
        let i = s.generation(model, now);
        Arc::clone(&s.generations[i].index)
    })?;
    Some(slot.brought_up(model))
}

/// A generation's index ([`index_of`]), behind a lock of its own, apart from the store's: held while the index is made or
/// brought up, so a second thread asking at once (two plans drawn side by side) waits for it and finds it up to date, where
/// it used to find none and make it again (ec's review of #90). The store's lock is never taken inside it.
#[derive(Default)]
pub(crate) struct IndexSlot(Mutex<Option<Arc<index::Index>>>);

impl IndexSlot {
    /// The index held, brought up to `model`; made where none is, or where a thread panicked bringing it up.
    pub(crate) fn brought_up(&self, model: &Model) -> Arc<index::Index> {
        let mut held = match self.0.lock() {
            Ok(held) => held,
            Err(poisoned) => {
                self.0.clear_poison();
                let mut held = poisoned.into_inner();
                *held = None;
                held
            }
        };
        let mut index = held.take().unwrap_or_else(|| Arc::new(index::Index::of(model)));
        Arc::make_mut(&mut index).bring_up(model);
        *held = Some(Arc::clone(&index));
        index
    }
}

/// How many local shapes the index kept for `model`'s families holds.
#[cfg(test)]
pub(crate) fn index_locals(model: &Model) -> usize {
    index_of(model).map_or(0, |i| i.locals_len())
}

/// How many segments of lines the index kept for `model`'s families holds, its local shapes' together.
#[cfg(test)]
pub(crate) fn index_lines(model: &Model) -> usize {
    index_of(model).map_or(0, |i| i.lines_len())
}

/// How many segments of components' lines this thread's plans have placed to find whether they reach the window, since it
/// began.
#[cfg(test)]
pub(crate) fn lines_placed() -> usize {
    LINES_PLACED.with(std::cell::Cell::get)
}

/// How many keys' adaptive curves made visible `model`'s generation keeps, and the bytes it counts them at.
#[cfg(test)]
pub(crate) fn kept_curves_held(model: &Model) -> (usize, usize) {
    with_store(|s| s.generations.iter().find(|g| g.families.is_of(&model.families)).map(|g| (g.curves.len(), g.curve_bytes)))
        .flatten()
        .unwrap_or((0, 0))
}

/// `f`, with the adaptive curves made visible a generation keeps on this thread held to `bytes`.
#[cfg(test)]
pub(crate) fn with_curve_budget<T>(bytes: usize, f: impl FnOnce() -> T) -> T {
    with_cell(&CURVE_BUDGET, Some(bytes), f)
}

/// The index kept for `model`'s families, brought up to it: what a test checks against one made afresh.
#[cfg(test)]
pub(crate) fn index_is_made_afresh(model: &Model) -> bool {
    index_of(model).is_some_and(|i| i.same_as_made(model))
}

/// How many entries of the index's cells this thread has looked at to take components out of them.
#[cfg(test)]
pub(crate) fn index_scanned() -> usize {
    index::scanned()
}

/// How many entries of the index this thread has found, cells it has looked in and candidates it has looked at.
#[cfg(test)]
pub(crate) fn index_counts() -> (usize, usize, usize) {
    index::counts()
}

/// How many components' keys this thread's drawings have made, not finding them in the index.
#[cfg(test)]
pub(crate) fn keys_made() -> usize {
    KEYS.with(std::cell::Cell::get)
}

/// How many unsharing passes this thread has made, and finer builds it has looked at in them.
#[cfg(test)]
pub(crate) fn unshares() -> (usize, usize) {
    UNSHARES.with(std::cell::Cell::get)
}

/// `key`'s envelope, where it is kept: `Some(None)` for one known to be unknown.
fn kept_envelope(model: &Model, key: &Arc<Key>) -> Option<Option<[[f64; 3]; 2]>> {
    with_store(|s| s.generations.iter().find(|g| g.families.is_of(&model.families))?.envelopes.get(key).copied()).flatten()
}

fn keep_envelopes(model: &Model, envelopes: &[(Arc<Key>, Envelope)]) {
    with_store(|s| {
        let now = s.tick();
        let i = s.generation(model, now);
        let g = &mut s.generations[i];
        if g.envelopes.len() + envelopes.len() > ENVELOPES {
            g.envelopes.clear();
        }
        g.envelopes.extend(envelopes.iter().cloned());
    });
}

/// `key`'s adaptive curves made visible, where `model`'s generation keeps them ([`Model::adaptive_curve_segments`]).
pub(crate) fn kept_curves(model: &Model, key: &Key) -> Option<Curves> {
    with_store(|s| s.generations.iter().find(|g| g.families.is_of(&model.families))?.curves.get(key).cloned()).flatten()
}

/// `curves`, `key`'s adaptive curves made visible, kept with `model`'s generation, counted at the room they hold; past
/// [`CURVE_BYTES`] it starts again, and curves that alone would pass it aren't kept.
pub(crate) fn keep_curves(model: &Model, key: Arc<Key>, curves: &Curves) {
    // The room its segments hold, its key's words and the entry's own: a key whose curves come to none still takes room.
    let bytes = curves.capacity() * std::mem::size_of::<[[f64; 3]; 2]>() + key.0.capacity() + key.1.capacity() + key.3.capacity() + 128;
    let most = curve_budget();
    if bytes > most {
        return;
    }
    with_store(|s| {
        let now = s.tick();
        let i = s.generation(model, now);
        let g = &mut s.generations[i];
        if g.curves.contains_key(&key) {
            return;
        }
        if g.curve_bytes.saturating_add(bytes) > most {
            g.curves.clear();
            g.curve_bytes = 0;
        }
        g.curve_bytes = g.curve_bytes.saturating_add(bytes);
        g.curves.insert(key, Arc::clone(curves));
    });
}

/// The most bytes of adaptive curves made visible a generation keeps: [`CURVE_BYTES`], or what a test holds it to.
fn curve_budget() -> usize {
    #[cfg(test)]
    if let Some(bytes) = CURVE_BUDGET.with(std::cell::Cell::get) {
        return bytes;
    }
    CURVE_BYTES
}

#[cfg(test)]
thread_local! {
    static FINE_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static DEFAULT_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static COARSE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static UNCULLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static UNINDEXED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static BUDGETS: std::cell::Cell<Option<[usize; 2]>> = const { std::cell::Cell::new(None) };
    static BUILD_THREADS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static UNSHARES: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
    static KEYS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LINES_PLACED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static CURVE_BUDGET: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// What the components a test's twin of a section's picture builds ask for: the section's ([`as_section`]).
    static WHOLE: std::cell::Cell<Option<SectionFine>> = const { std::cell::Cell::new(None) };
    /// The workers a test asks for: none asked, the plan's; `Some(None)`, this thread alone.
    static TEST_POOL: std::cell::RefCell<Option<Option<Arc<rayon::ThreadPool>>>> = const { std::cell::RefCell::new(None) };
}

/// `f` with `cell` set to `value`, and back to what it was however `f` ends.
#[cfg(test)]
fn with_cell<V: Copy + 'static, T>(cell: &'static std::thread::LocalKey<std::cell::Cell<V>>, value: V, f: impl FnOnce() -> T) -> T {
    struct Back<V: Copy + 'static>(&'static std::thread::LocalKey<std::cell::Cell<V>>, V);
    impl<V: Copy + 'static> Drop for Back<V> {
        fn drop(&mut self) {
            self.0.with(|c| c.set(self.1));
        }
    }
    let _back = Back(cell, cell.with(|c| c.replace(value)));
    f()
}

/// `f`, with the plans, sections and elevations it draws on this thread built at the default however near they are: as before
/// GEO-2c, to compare.
#[cfg(test)]
pub(crate) fn without_fineness<T>(f: impl FnOnce() -> T) -> T {
    with_cell(&COARSE, true, f)
}

/// `f`, with what it builds of the model's components on this thread through a [`Components`] of its own built as a section's
/// drawing that asks for `fine` builds them: the whole scene a test holds the section's picture to.
#[cfg(test)]
pub(crate) fn as_section<T>(fine: Option<SectionFine>, f: impl FnOnce() -> T) -> T {
    with_cell(&WHOLE, fine, f)
}

/// `f`, with the plans it draws on this thread building and drawing every component wherever it is: as before GEO-2g, to
/// compare.
#[cfg(test)]
pub(crate) fn without_culling<T>(f: impl FnOnce() -> T) -> T {
    with_cell(&UNCULLED, true, f)
}

/// `f`, with the plans it draws on this thread finding their components among all of them, not through the index: as
/// before GEO-2g-2, to compare.
#[cfg(test)]
pub(crate) fn without_index<T>(f: impl FnOnce() -> T) -> T {
    with_cell(&UNINDEXED, true, f)
}

/// `f`, with what it keeps on this thread kept within `bytes` a tier.
#[cfg(test)]
pub(crate) fn with_budget<T>(bytes: usize, f: impl FnOnce() -> T) -> T {
    with_budgets([bytes, bytes], f)
}

/// `f`, with what it keeps on this thread kept within `bytes`: the default builds' tier and the finer ones'.
#[cfg(test)]
pub(crate) fn with_budgets<T>(bytes: [usize; 2], f: impl FnOnce() -> T) -> T {
    with_cell(&BUDGETS, Some(bytes), f)
}

/// Whether each finer build kept is charged what it takes, but where its default one, kept, shares it.
#[cfg(test)]
pub(crate) fn kept_finer_honest() -> bool {
    with_store(|s| {
        s.generations.iter().all(|g| {
            g.shapes.iter().filter(|(k, _)| k.1 != Fineness::DEFAULT).all(|((key, _), shape)| {
                let shared = g.shapes.get(&(Arc::clone(key), Fineness::DEFAULT)).is_some_and(|d| Arc::ptr_eq(&d.built, &shape.built));
                shared || shape.bytes == estimate(&shape.built.pieces) + shape.extra
            })
        })
    })
    .unwrap_or(false)
}

/// `f`, with the plans it draws on this thread built on `threads` workers of their own (one: on this thread).
#[cfg(test)]
pub(crate) fn with_threads<T>(threads: usize, f: impl FnOnce() -> T) -> T {
    type Pool = Option<Option<Arc<rayon::ThreadPool>>>;
    struct Back(Pool);
    impl Drop for Back {
        fn drop(&mut self) {
            let was = self.0.take();
            TEST_POOL.with(|p| *p.borrow_mut() = was);
        }
    }
    let pool = (threads > 1).then(|| rayon::ThreadPoolBuilder::new().num_threads(threads).build().ok().map(Arc::new)).flatten();
    BUILD_THREADS.with(|b| b.set(0));
    let _back = Back(TEST_POOL.with(|p| p.replace(Some(pool))));
    f()
}

/// The most threads one batch of builds was spread over on this thread, since [`with_threads`] last began.
#[cfg(test)]
pub(crate) fn build_threads() -> usize {
    BUILD_THREADS.with(std::cell::Cell::get)
}

/// A value of a component's that makes its build panic, in tests.
#[cfg(test)]
pub(crate) const PANIC_PROBE: f64 = -4242.0;

/// How many components this thread has built finer than the default, not finding them kept.
#[cfg(test)]
pub(crate) fn fine_builds() -> usize {
    FINE_BUILDS.with(std::cell::Cell::get)
}

/// How many components this thread has built, at the default or finer, not finding them kept.
#[cfg(test)]
pub(crate) fn builds() -> usize {
    fine_builds() + DEFAULT_BUILDS.with(std::cell::Cell::get)
}

/// Whether a generation of `families` is kept.
#[cfg(test)]
pub(crate) fn keeps(families: &crate::shared::Identity<BTreeMap<String, crate::family::Family>>) -> bool {
    with_store(|s| s.generations.iter().any(|g| g.families.is(families))).unwrap_or(false)
}

/// How many finer builds are kept as their default ones, shared, and how many of their own.
#[cfg(test)]
pub(crate) fn kept_finer() -> (usize, usize) {
    with_store(|s| {
        let mut out = (0, 0);
        for g in &s.generations {
            for ((key, fineness), shape) in g.shapes.iter().filter(|(k, _)| k.1 != Fineness::DEFAULT) {
                let _ = fineness;
                match g.shapes.get(&(Arc::clone(key), Fineness::DEFAULT)) {
                    Some(d) if Arc::ptr_eq(&d.built, &shape.built) => out.0 += 1,
                    _ => out.1 += 1,
                }
            }
        }
        out
    })
    .unwrap_or_default()
}

/// How many shapes are kept, of every generation and tier.
#[cfg(test)]
pub(crate) fn kept_shapes() -> usize {
    with_store(|s| s.generations.iter().map(|g| g.shapes.len()).sum()).unwrap_or_default()
}

/// The bytes kept, each tier's, as counted and as summed afresh.
#[cfg(test)]
pub(crate) fn kept_bytes() -> ([usize; 2], [usize; 2]) {
    with_store(|s| {
        let mut summed = [0, 0];
        for (k, shape) in s.generations.iter().flat_map(|g| g.shapes.iter()) {
            summed[tier(k.1)] += shape.bytes;
        }
        (s.bytes, summed)
    })
    .unwrap_or_default()
}
