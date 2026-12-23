//! Curves joined into chains, as Revit's Create Form takes the lines selected: lines, polylines, splines and Beziers that meet
//! end to end make one profile, open or closed, whichever way each was drawn. They are joined where the family is evaluated,
//! since where their ends are changes with its parameters and placement. Two ends meet when they are within [`JOIN_TOL`] of
//! each other (a point the two curves share is exactly there); a curve closed already stands alone. Detail:
//! [adaptive families](../../../../docs/areas/adaptive-families.md#chains).
use super::frame::{EPS, norm};
use super::{Curve, Evaluated, Evaluation, Frame, MAX_NODES};
use crate::view3d::{P3, add, mul, sub};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// How far apart, mm, two curves' ends may be and still meet: a hundredth of a millimetre, below anything a drawing shows.
pub const JOIN_TOL: f64 = 0.01;
/// The most points a chain of more than one curve is built with.
pub const MAX_CHAIN_POINTS: usize = 1024;

/// The curves a form is made of: one curve's id, or the ids of several that meet end to end and are joined into one profile
/// when the form is evaluated. In a file one id is a string, as before chains, and several a list; either reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chain(pub Vec<String>);

impl Chain {
    /// Its curves' ids, the first the one the chain is walked from.
    pub fn ids(&self) -> &[String] {
        &self.0
    }
}
impl From<&str> for Chain {
    fn from(id: &str) -> Self {
        Chain(vec![id.to_string()])
    }
}
impl From<String> for Chain {
    fn from(id: String) -> Self {
        Chain(vec![id])
    }
}
impl From<Vec<String>> for Chain {
    fn from(ids: Vec<String>) -> Self {
        Chain(ids)
    }
}
impl From<&[String]> for Chain {
    fn from(ids: &[String]) -> Self {
        Chain(ids.to_vec())
    }
}
impl Serialize for Chain {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.0.as_slice() {
            [one] => s.serialize_str(one),
            many => many.serialize(s),
        }
    }
}
impl<'de> Deserialize<'de> for Chain {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum In {
            One(String),
            Many(Vec<String>),
        }
        Ok(match In::deserialize(d)? {
            In::One(id) => Chain(vec![id]),
            In::Many(ids) => Chain(ids),
        })
    }
}

/// Where an open run of curves fails to close: how far apart its two free ends are, and the point halfway between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub distance: f64,
    pub at: P3,
}
impl Gap {
    /// "a gap of 3.2 mm at (100, 0, 0)".
    pub fn describe(&self) -> String {
        format!("a gap of {} mm at {}", mm(self.distance), place(self.at))
    }
}

/// Curves of a selection that meet end to end.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Its curves' ids, in the order they were given.
    pub curves: Vec<String>,
    /// Whether they close into a loop (or the one curve is closed).
    pub closed: bool,
    /// Open, where its two free ends are apart; none when it is closed.
    pub gap: Option<Gap>,
}

/// A length for a message: to the hundredth of a millimetre, without trailing zeros.
fn mm(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}
fn place(p: P3) -> String {
    format!("({}, {}, {})", mm(p[0]), mm(p[1]), mm(p[2]))
}
/// `a`, `a` and `b`, `a`, `b` and `c`.
fn listed(ids: &[&str]) -> String {
    let quoted: Vec<String> = ids.iter().map(|id| format!("`{id}`")).collect();
    match quoted.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The curves `ids` names as `evaluation` has them; refused for none, too many, one named twice, or one that isn't an evaluated
/// curve.
fn evaluated(ids: &[String], evaluation: &Evaluation) -> Result<Vec<Curve>, String> {
    if ids.is_empty() {
        return Err("Name at least one curve to make a form of".into());
    }
    if ids.len() > MAX_NODES {
        return Err(format!("A chain joins at most {MAX_NODES} curves"));
    }
    let mut seen = BTreeSet::new();
    ids.iter()
        .map(|id| {
            if !seen.insert(id.as_str()) {
                return Err(format!("`{id}` is named twice in one chain: name each curve once"));
            }
            match evaluation.values.get(id) {
                Some(Evaluated::Curve { curve }) if !curve.controls.is_empty() => Ok(curve.clone()),
                _ => Err(format!("`{id}` is not an evaluated curve: a form is made of lines, polylines, splines or Beziers")),
            }
        })
        .collect()
}

/// A curve's two ends: its first control and its last (a Bezier's end points, a spline's first and last points).
fn ends(c: &Curve) -> [P3; 2] {
    let first = c.controls.first().map_or([0.; 3], |f| f.origin);
    let last = c.controls.last().map_or(first, |f| f.origin);
    [first, last]
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}
fn unite(parent: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(parent, a), root(parent, b));
    if a != b {
        parent[a.max(b)] = a.min(b);
    }
}

/// The curves joined: each connected run, its pieces in walk order (a piece and whether it runs reversed), and whether it
/// closes. Pieces are indexes into the curves given; runs are in the order of their first piece given.
struct Joined {
    runs: Vec<(Vec<(usize, bool)>, bool)>,
    /// Each end (piece `i`'s start is `2i`, its end `2i + 1`): the other piece's end it meets, if any.
    partner: Vec<Option<usize>>,
}

fn join_all(ids: &[String], curves: &[Curve]) -> Result<Joined, String> {
    let n = curves.len();
    let points: Vec<P3> = curves.iter().flat_map(ends).collect();
    let open = |e: usize| !curves[e / 2].closed;
    // Ends within the tolerance of each other, transitively, are one place.
    let mut parent: Vec<usize> = (0..2 * n).collect();
    for a in 0..2 * n {
        for b in a + 1..2 * n {
            if open(a) && open(b) && norm(sub(points[a], points[b])) <= JOIN_TOL {
                unite(&mut parent, a, b);
            }
        }
    }
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); 2 * n];
    for e in (0..2 * n).filter(|e| open(*e)) {
        let r = root(&mut parent, e);
        members[r].push(e);
    }
    let mut partner = vec![None; 2 * n];
    for m in &members {
        if m.len() >= 3 {
            let mut pieces: Vec<&str> = m.iter().map(|e| ids[e / 2].as_str()).collect();
            pieces.dedup();
            return Err(format!(
                "{} meet at one place, {}: a chain can't branch there; select one path through it",
                listed(&pieces),
                place(points[m[0]])
            ));
        }
        // A curve whose own two ends meet is no joint: it is open, as drawn.
        if let [a, b] = m.as_slice()
            && a / 2 != b / 2
        {
            partner[*a] = Some(*b);
            partner[*b] = Some(*a);
        }
    }
    // Pieces joined through their ends, as runs.
    let mut pieces: Vec<usize> = (0..n).collect();
    for (e, p) in partner.iter().enumerate() {
        if let Some(p) = p {
            unite(&mut pieces, e / 2, p / 2);
        }
    }
    let mut runs = Vec::new();
    let mut done = vec![false; n];
    for first in 0..n {
        if done[first] {
            continue;
        }
        let r = root(&mut pieces, first);
        let members: Vec<usize> = (0..n).filter(|i| root(&mut pieces, *i) == r).collect();
        for m in &members {
            done[*m] = true;
        }
        let walk = |start: usize| -> Vec<(usize, bool)> {
            // From end `start`, across its piece to the other end, then on through the end that meets it.
            let mut out = Vec::new();
            let mut end = start;
            while out.len() <= members.len() {
                let piece = end / 2;
                if out.iter().any(|(p, _)| *p == piece) {
                    break;
                }
                out.push((piece, end % 2 == 1));
                let other = end ^ 1;
                match partner[other] {
                    Some(next) => end = next,
                    None => break,
                }
            }
            out
        };
        let free: Vec<usize> = members.iter().flat_map(|p| [2 * p, 2 * p + 1]).filter(|e| partner[*e].is_none()).collect();
        let closed = if members.len() == 1 { curves[first].closed } else { free.is_empty() };
        let order = if members.len() == 1 {
            vec![(first, false)]
        } else if closed {
            // Round the loop from the first curve given, the way it was drawn.
            walk(2 * first)
        } else {
            // From the free end that runs the first curve given as it was drawn, so that open profiles drawn the same way run
            // the same way, whichever order their curves are given in.
            let a = walk(free.first().copied().unwrap_or(2 * first));
            let drawn = a.iter().find(|(p, _)| *p == first).is_none_or(|(_, reversed)| !reversed);
            if drawn { a } else { a.iter().rev().map(|(p, r)| (*p, !r)).collect() }
        };
        if order.len() != members.len() {
            return Err(format!(
                "The curves {} could not be walked end to end",
                listed(&members.iter().map(|m| ids[*m].as_str()).collect::<Vec<_>>())
            ));
        }
        runs.push((order, closed));
    }
    Ok(Joined { runs, partner })
}

/// A piece's points as frames, as it runs: a line's or a polyline's own points; a spline's or a Bezier's as it is drawn, each
/// with the up its stations have and X along it.
fn frames(c: &Curve) -> Result<Vec<Frame>, String> {
    if !(c.bezier || c.spline) {
        return Ok(c.controls.clone());
    }
    let stations = c.stations()?;
    let k = stations.len();
    Ok((0..k)
        .map(|i| {
            let (p, up) = stations[i];
            let along = sub(stations[(i + 1).min(k - 1)].0, stations[i.saturating_sub(1)].0);
            Frame::from_z(p, up, along).unwrap_or_else(|_| Frame::at(p))
        })
        .collect())
}

/// What a span of a joined curve comes from: the curve given (its place among the ids), which of its spans as it was drawn,
/// from 0 (a polyline's segment, a spline's or a Bezier's piece between two of the points it is drawn with), and whether the
/// chain runs it the other way from the way it was drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Source {
    pub curve: usize,
    pub span: usize,
    pub reversed: bool,
}

/// The pieces of `order` as one curve: their points in turn, each joint once and a loop's first point not again at its end;
/// and what each of its spans comes from.
fn composite(curves: &[Curve], order: &[(usize, bool)], closed: bool) -> Result<(Curve, Vec<Source>), String> {
    let mut controls: Vec<Frame> = Vec::new();
    let mut sources: Vec<Source> = Vec::new();
    for (k, (piece, reversed)) in order.iter().enumerate() {
        let mut f = frames(&curves[*piece])?;
        // Its spans as the chain runs them: back from its last when it runs the other way.
        let spans = f.len().saturating_sub(1);
        sources.extend((0..spans).map(|i| Source { curve: *piece, span: if *reversed { spans - 1 - i } else { i }, reversed: *reversed }));
        if *reversed {
            f.reverse();
        }
        controls.extend(f.into_iter().skip(usize::from(k > 0)));
        if controls.len() > MAX_CHAIN_POINTS + 1 {
            return Err(format!("A chain of curves is built with at most {MAX_CHAIN_POINTS} points: join fewer, or simpler, curves"));
        }
    }
    if closed {
        controls.pop();
    }
    if controls.len() > MAX_CHAIN_POINTS {
        return Err(format!("A chain of curves is built with at most {MAX_CHAIN_POINTS} points: join fewer, or simpler, curves"));
    }
    if closed && controls.len() < 3 {
        return Err("The curves close with fewer than three points, so they enclose nothing".into());
    }
    let count = if closed { controls.len() } else { controls.len().saturating_sub(1) };
    for i in 0..count {
        let (a, b) = (controls[i].origin, controls[(i + 1) % controls.len()].origin);
        if norm(sub(b, a)) < EPS {
            return Err(format!("The chain has a zero-length segment at {}", place(a)));
        }
    }
    Ok((Curve { controls, closed, bezier: false, spline: false }, sources))
}

/// The nearest two free ends of different runs: where the curves come nearest to joining.
fn nearest_gap(curves: &[Curve], joined: &Joined) -> Option<Gap> {
    let mut run_of = vec![usize::MAX; curves.len()];
    for (r, (order, _)) in joined.runs.iter().enumerate() {
        for (p, _) in order {
            if let Some(slot) = run_of.get_mut(*p) {
                *slot = r;
            }
        }
    }
    let points: Vec<P3> = curves.iter().flat_map(ends).collect();
    let free: Vec<usize> = (0..points.len()).filter(|e| !curves[e / 2].closed && joined.partner[*e].is_none()).collect();
    let mut best: Option<Gap> = None;
    for (i, a) in free.iter().enumerate() {
        for b in &free[i + 1..] {
            if run_of[a / 2] == run_of[b / 2] {
                continue;
            }
            let distance = norm(sub(points[*a], points[*b]));
            if best.is_none_or(|g| distance < g.distance) {
                best = Some(Gap { distance, at: mul(add(points[*a], points[*b]), 0.5) });
            }
        }
    }
    best
}

/// The curves `ids` names, as `evaluation` has them, joined into the one curve an operation is made of: one id gives that
/// curve as it is; several are walked end to end, each turned round where it runs the other way: a loop when they close,
/// round from the first; open, the way the first was drawn. Refused when they branch, or don't join into one run (saying where they come nearest).
pub fn join(ids: &[String], evaluation: &Evaluation) -> Result<Curve, String> {
    join_traced(ids, evaluation).map(|(curve, _)| curve)
}

/// As [`join`], with what each span of the joined curve comes from ([`Source`]), in turn: one line's or polyline's own spans;
/// none for one spline or Bezier, whose span is the whole of it.
pub(super) fn join_traced(ids: &[String], evaluation: &Evaluation) -> Result<(Curve, Vec<Source>), String> {
    let curves = evaluated(ids, evaluation)?;
    if let [one] = curves.as_slice() {
        let sources = if one.bezier || one.spline {
            Vec::new()
        } else {
            (0..one.spans()).map(|span| Source { curve: 0, span, reversed: false }).collect()
        };
        return Ok((one.clone(), sources));
    }
    if let Some(i) = curves.iter().position(|c| c.closed) {
        return Err(format!("`{}` is closed already, a profile of its own: join only open curves", ids[i]));
    }
    let joined = join_all(ids, &curves)?;
    match joined.runs.as_slice() {
        [(order, closed)] => composite(&curves, order, *closed),
        _ => Err(match nearest_gap(&curves, &joined) {
            Some(gap) => format!("The curves don't join into one chain: {} between them", gap.describe()),
            None => "The curves don't join into one chain".into(),
        }),
    }
}

/// The curves `ids` names, as `evaluation` has them, split into the runs that meet end to end, in the order of each run's first
/// curve given: each closed or open, with where an open one's ends are apart. Refused when the curves branch.
pub fn groups(ids: &[String], evaluation: &Evaluation) -> Result<Vec<Group>, String> {
    let curves = evaluated(ids, evaluation)?;
    let joined = join_all(ids, &curves)?;
    Ok(joined
        .runs
        .iter()
        .map(|(order, closed)| {
            let mut pieces: Vec<usize> = order.iter().map(|(p, _)| *p).collect();
            pieces.sort_unstable();
            let gap = (!closed).then(|| {
                let first = order.first().map_or(0, |(p, r)| 2 * p + usize::from(*r));
                let last = order.last().map_or(0, |(p, r)| 2 * p + usize::from(!*r));
                let points: Vec<P3> = curves.iter().flat_map(ends).collect();
                let (a, b) = (points[first], points[last]);
                Gap { distance: norm(sub(a, b)), at: mul(add(a, b), 0.5) }
            });
            Group { curves: pieces.into_iter().map(|p| ids[p].clone()).collect(), closed: *closed, gap }
        })
        .collect())
}
