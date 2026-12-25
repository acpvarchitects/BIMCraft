//! Survey areas and drawn items back in from IFC: the `IfcAnnotation`s BIMCraft writes them as (`ifc::SURVEY_SET`), each
//! related to the product of its host by an `IfcRelAssignsToProduct`. An area comes back on the face of what that product came
//! in as, in two steps. [`read`], with the other elements, before the project's parameters are read (so its values of them come
//! back as anyone's): its host, its face, what the survey said of it and its set's `Outline`. [`settle`], once its host has its
//! GUID and its openings: its outline and holes, `Outline`'s once it passes the rules an area's outline keeps and its net patch
//! on the face lies within a millimetre of the file's shape, or, where it has none or one that breaks them, rebuilt from that
//! shape mapped back onto the face. What it measured when it went out is only checked, never kept: the area measures itself
//! where its host stands. An area whose host didn't come in, whose face its host hasn't, or that has no outline is left out and
//! said; a value of its set that breaks a rule is left out of it and said. Photos never come back: the export doesn't write
//! them.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::decay::Decay;
use crate::face::FaceId;
use crate::geom::{self, P2};
use crate::ifc::{SURVEY_OBSERVATION_TYPE, SURVEY_OPEN_CRACK};
use crate::model::{Element, Guid, Id, MAX_COORD, MAX_POINTS, Model};
use crate::step::{Entity, V};
use crate::survey_area::{Crack, MAX_NOTE, MAX_SURVEYS, Method, SEVERITY, Survey, SurveyArea, SurveyKind};
use crate::view3d::{P3, add, dot, mul, sub};

use super::{Reader, clip, real, reference, refs, text};

/// How far an outline's net patch on its face may be from the shape the file gives it, mm, before the import says so.
const TOLERANCE: f64 = 1.0;

/// The most triangles of an area's shape an import reads.
const MAX_SHAPE: usize = 100_000;

/// The most boxes the check of one area's outline against its shape looks a corner up in.
const MAX_CHECK: usize = 50_000_000;

/// The most boxes the checks of all of a file's areas look corners up in: past it, the rest go unchecked, said.
const MAX_CHECKS: usize = 500_000_000;

/// The longest `Outline` read, bytes: [`MAX_POINTS`] points, each two numbers written long.
const MAX_OUTLINE: usize = MAX_POINTS * 64;

/// What the import brings in of survey areas, and what it needs of the rest of it.
pub(super) struct Context<'r, 'a> {
    pub r: &'r Reader<'a>,
    pub ids: &'r [u64],
}

/// An outline and its holes, in a face's `(u, v)`.
type Rings = (Vec<P2>, Vec<Vec<P2>>);

/// What [`read`] made of the file and the import keeps of it, for each annotation: what it made, the file's annotation, its
/// name in what the import says, its `Outline` (in the file's mm, a top's or a bottom's in the file's plan), what it measured
/// when it went out, and what the import has to say of it so far.
pub(super) struct Read {
    id: Id,
    step: u64,
    name: String,
    outline: Option<Result<Rings, String>>,
    measured: HashMap<String, f64>,
    notes: Vec<String>,
}

/// A face as listings name it ([`FaceId::name`]): `exterior`, `side 2`.
fn face_named(t: &str) -> Option<FaceId> {
    Some(match t.trim().to_ascii_lowercase().as_str() {
        "exterior" => FaceId::Exterior,
        "interior" => FaceId::Interior,
        "start" => FaceId::Start,
        "end" => FaceId::End,
        "top" => FaceId::Top,
        "bottom" => FaceId::Bottom,
        other => FaceId::Side(other.strip_prefix("side")?.trim().parse().ok()?),
    })
}

/// A text value as written, untrimmed.
fn raw(v: Option<&V>) -> Option<&str> {
    match v? {
        V::Str(s) => Some(s),
        V::Typed(_, inner) => raw(Some(inner)),
        _ => None,
    }
}

/// A note as an area may hold it: up to [`MAX_NOTE`] characters, no control characters but line breaks and tabs.
fn note(t: &str) -> String {
    t.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').take(MAX_NOTE).collect()
}

/// One line of up to [`crate::model::MAX_TEXT`] characters.
fn line(t: &str) -> String {
    clip(&t.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The outline and holes an `Outline` property holds: JSON, `{"outline": [[u, v], …], "holes": [[[u, v], …], …]}`, in the
/// file's length unit, `mm` of a millimetre.
fn outline_said(t: &str, mm: f64) -> Result<Rings, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Said {
        outline: Vec<P2>,
        #[serde(default)]
        holes: Vec<Vec<P2>>,
    }
    if t.len() > MAX_OUTLINE {
        return Err(format!("its Outline is longer than the {MAX_OUTLINE} characters of {MAX_POINTS} points"));
    }
    let said: Said = serde_json::from_str(t).map_err(|e| format!("its Outline isn't an outline and holes: {e}"))?;
    let points = said.outline.len() + said.holes.iter().map(Vec::len).sum::<usize>();
    if points > MAX_POINTS {
        return Err(format!("its Outline has {points} points, past {MAX_POINTS}"));
    }
    let scale = |ring: Vec<P2>| ring.into_iter().map(|p| P2(p.0 * mm, p.1 * mm)).collect::<Vec<_>>();
    let (outline, holes) = (scale(said.outline), said.holes.into_iter().map(scale).collect::<Vec<_>>());
    // How far out its points may be is the area's rule, once a top's are brought near the origin with its shape.
    if outline.iter().chain(holes.iter().flatten()).any(|p| !(p.0.is_finite() && p.1.is_finite())) {
        return Err("its Outline has a point that isn't a number".into());
    }
    Ok((outline, holes))
}

/// Unset nominal values and blank text leave an optional field absent. Malformed values still leave out the annotation.
fn crack_data<'a>(r: &Reader, property: impl Fn(&str) -> Option<&'a Entity>) -> Result<Crack, String> {
    let filled = |name| property(name).filter(|p| !matches!((p.name.as_str(), p.args.get(2)), ("IFCPROPERTYSINGLEVALUE", Some(V::Null))));
    let words = |name| {
        filled(name)
            .map(|p| {
                (p.name == "IFCPROPERTYSINGLEVALUE").then(|| raw(p.args.get(2))).flatten().ok_or_else(|| format!("its {name} isn't text"))
            })
            .transpose()
            .map(|value| value.filter(|word| !word.trim().is_empty()).map(str::to_string))
    };
    let width_mm = filled("CrackWidth")
        .map(|p| match (p.name.as_str(), p.args.get(2)) {
            ("IFCPROPERTYSINGLEVALUE", v @ Some(V::Typed(kind, _))) if kind == "IFCPOSITIVELENGTHMEASURE" => {
                r.len(v).ok_or_else(|| "its crack width isn't a number".to_string())
            }
            _ => Err("its crack width isn't an IfcPositiveLengthMeasure".into()),
        })
        .transpose()?;
    Ok(Crack { width_mm, direction: words("CrackDirection")?, evolution: words("CrackEvolution")?, observed_on: words("ObservedOn")? })
}

/// The rings that bound triangles `tris` in `(u, v)`: their edges that only one of them has, an edge split where another's
/// corner lies on it, chained. Points meet to the thousandth of a millimetre.
fn rings_of(tris: &[[P2; 3]]) -> Vec<Vec<P2>> {
    type K = (i64, i64);
    let key = |p: P2| ((p.0 * 1000.0).round() as i64, (p.1 * 1000.0).round() as i64);
    let back = |k: K| P2(k.0 as f64 / 1000.0, k.1 as f64 / 1000.0);
    let keyed: Vec<[K; 3]> = tris
        .iter()
        .map(|t| t.map(key))
        .filter(|[a, b, c]| {
            let cross = i128::from(b.0 - a.0) * i128::from(c.1 - a.1) - i128::from(b.1 - a.1) * i128::from(c.0 - a.0);
            cross != 0
        })
        .collect();
    let mut corners: Vec<K> = keyed.iter().flatten().copied().collect();
    corners.sort_unstable();
    corners.dedup();
    // Each edge in pieces, between the corners on it; how many triangles have each piece.
    let mut count: HashMap<(K, K), usize> = HashMap::new();
    for t in &keyed {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (lo, hi) = (a.0.min(b.0), a.0.max(b.0));
            let from = corners.partition_point(|c| c.0 < lo);
            let d = (i128::from(b.0 - a.0), i128::from(b.1 - a.1));
            let len2 = d.0 * d.0 + d.1 * d.1;
            let mut on: Vec<(i128, K)> = corners[from..]
                .iter()
                .take_while(|c| c.0 <= hi)
                .filter(|c| **c != a && **c != b && c.1 >= a.1.min(b.1) && c.1 <= a.1.max(b.1))
                .filter_map(|c| {
                    let v = (i128::from(c.0 - a.0), i128::from(c.1 - a.1));
                    let along = v.0 * d.0 + v.1 * d.1;
                    let cross = d.0 * v.1 - d.1 * v.0;
                    // Within 2 µm of the edge, strictly between its ends.
                    (along > 0 && along < len2 && cross * cross <= 4 * len2).then_some((along, *c))
                })
                .collect();
            on.sort_unstable();
            let mut at = a;
            for next in on.into_iter().map(|(_, c)| c).chain(std::iter::once(b)) {
                *count.entry(if at < next { (at, next) } else { (next, at) }).or_default() += 1;
                at = next;
            }
        }
    }
    let mut next: BTreeMap<K, Vec<K>> = BTreeMap::new();
    for ((a, b), n) in &count {
        if n % 2 == 1 {
            next.entry(*a).or_default().push(*b);
            next.entry(*b).or_default().push(*a);
        }
    }
    let mut rings = Vec::new();
    while let Some(start) = next.keys().next().copied() {
        let mut ring = vec![start];
        let mut at = start;
        while let Some(to) = next.get_mut(&at).and_then(Vec::pop) {
            if let Some(i) = next.get(&to).and_then(|b| b.iter().position(|x| *x == at))
                && let Some(b) = next.get_mut(&to)
            {
                b.swap_remove(i);
            }
            for k in [at, to] {
                if next.get(&k).is_some_and(Vec::is_empty) {
                    next.remove(&k);
                }
            }
            if to == start {
                break;
            }
            ring.push(to);
            at = to;
        }
        next.remove(&start);
        let ring: Vec<P2> = ring.into_iter().map(back).collect();
        let ring = straight(&ring);
        if ring.len() >= 3 && geom::area(&ring).abs() > 1e-6 {
            rings.push(ring);
        }
    }
    rings
}

/// `ring` without the corners on a straight line between their neighbours.
fn straight(ring: &[P2]) -> Vec<P2> {
    let n = ring.len();
    (0..n)
        .filter(|&i| {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            geom::dist_to_segment(b, a, c) > 1e-3
        })
        .map(|i| ring[i])
        .collect()
}

/// The outline and holes of the rings bounding a shape: the largest is the outline, those inside it its holes. The rest, other
/// pieces of the shape apart from it, are counted.
fn outline_of(rings: Vec<Vec<P2>>) -> Option<(Vec<P2>, Vec<Vec<P2>>, usize)> {
    let i = (0..rings.len()).max_by(|a, b| geom::area(&rings[*a]).abs().total_cmp(&geom::area(&rings[*b]).abs()))?;
    let mut rings = rings;
    let outline = rings.swap_remove(i);
    let (holes, apart): (Vec<_>, Vec<_>) = rings.into_iter().partition(|r| r.first().is_some_and(|q| geom::contains(&outline, *q)));
    Some((outline, holes, apart.len()))
}

/// The triangles of annotation `x`'s shape, in model coordinates; none past [`MAX_SHAPE`].
fn triangles(r: &Reader, x: &Entity) -> Option<Vec<[P3; 3]>> {
    let frame = r.frame(x);
    let mut faces = Vec::new();
    for (_, items) in r.reps(x) {
        for item in items {
            r.faces(item, 0, &mut faces);
            if faces.len() > MAX_SHAPE {
                return None;
            }
        }
    }
    Some(
        faces
            .iter()
            .flat_map(|face| {
                let pts: Vec<P3> = face
                    .iter()
                    .map(|p| {
                        let q = frame.at(*p);
                        [q[0] - r.shift.0, q[1] - r.shift.1, q[2]]
                    })
                    .collect();
                (1..pts.len().saturating_sub(1)).map(move |k| [pts[0], pts[k], pts[k + 1]]).collect::<Vec<_>>()
            })
            .collect(),
    )
}

/// How far point `p` is from triangle `t`.
fn distance(p: P3, [a, b, c]: [P3; 3]) -> f64 {
    // The nearest point of the triangle (Ericson, Real-Time Collision Detection, 5.1.5).
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    let near = if d1 <= 0.0 && d2 <= 0.0 {
        a
    } else {
        let bp = sub(p, b);
        let (d3, d4) = (dot(ab, bp), dot(ac, bp));
        let cp = sub(p, c);
        let (d5, d6) = (dot(ab, cp), dot(ac, cp));
        let (vc, vb, va) = (d1 * d4 - d3 * d2, d5 * d2 - d1 * d6, d3 * d6 - d5 * d4);
        if d3 >= 0.0 && d4 <= d3 {
            b
        } else if d6 >= 0.0 && d5 <= d6 {
            c
        } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            add(a, mul(ab, d1 / (d1 - d3)))
        } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            add(a, mul(ac, d2 / (d2 - d6)))
        } else if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
            add(b, mul(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))))
        } else {
            let den = va + vb + vc;
            if den.abs() < 1e-18 {
                return [a, b, c].iter().map(|q| dot(sub(p, *q), sub(p, *q)).sqrt()).fold(f64::INFINITY, f64::min);
            }
            add(a, add(mul(ab, vb / den), mul(ac, vc / den)))
        }
    };
    let d = sub(p, near);
    dot(d, d).sqrt()
}

/// The area of triangles in space, mm².
fn area3(tris: &[[P3; 3]]) -> f64 {
    tris.iter()
        .map(|[a, b, c]| {
            let n = crate::view3d::cross(sub(*b, *a), sub(*c, *a));
            dot(n, n).sqrt() / 2.0
        })
        .sum()
}

/// A triangle's box, grown by [`TOLERANCE`].
fn reach(t: &[P3; 3]) -> [P3; 2] {
    let lo = std::array::from_fn(|i| t.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min) - TOLERANCE);
    let hi = std::array::from_fn(|i| t.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max) + TOLERANCE);
    [lo, hi]
}

/// Whether every corner of `ours` lies within [`TOLERANCE`] of a triangle of `theirs`, and every corner of `theirs` of one of
/// `ours`: a corner is measured only to the triangles whose box, grown by the tolerance, holds it. None where that is more
/// boxes to look in than [`MAX_CHECK`], or than what is left of the import's `budget`, which it takes them from.
fn alike(ours: &[[P3; 3]], theirs: &[[P3; 3]], budget: &mut usize) -> Option<bool> {
    let cost = ours.len().saturating_mul(theirs.len()).saturating_mul(6);
    if cost > MAX_CHECK || cost > *budget {
        return None;
    }
    *budget -= cost;
    let within = |a: &[[P3; 3]], b: &[[P3; 3]]| {
        let boxes: Vec<[P3; 2]> = b.iter().map(reach).collect();
        a.iter().flatten().all(|p| {
            b.iter().zip(&boxes).any(|(t, [lo, hi])| (0..3).all(|i| lo[i] <= p[i] && p[i] <= hi[i]) && distance(*p, *t) <= TOLERANCE)
        })
    };
    Some(within(ours, theirs) && within(theirs, ours))
}

/// Triangles in a face's `(u, v)` that go round (a round column's side, once round every `period`), laid out flat: cut where
/// none of them is, so one across where `u` starts again stays whole.
fn unwrapped(tris: Vec<[P2; 3]>, period: f64) -> Vec<[P2; 3]> {
    if period.is_nan() || period <= 0.0 || tris.is_empty() {
        return tris;
    }
    // Each triangle as it lies, turned whole where it crosses where `u` starts again, and the u it covers round the circle.
    let laid: Vec<[P2; 3]> = tris
        .into_iter()
        .map(|t| {
            let wrapped = t.map(|q| P2(q.0.rem_euclid(period), q.1));
            let (lo, hi) = wrapped.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| (l.min(q.0), h.max(q.0)));
            if hi - lo > period / 2.0 { wrapped.map(|q| P2(if q.0 < period / 2.0 { q.0 + period } else { q.0 }, q.1)) } else { wrapped }
        })
        .collect();
    let mut spans: Vec<(f64, f64)> =
        laid.iter().map(|t| t.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| (l.min(q.0), h.max(q.0)))).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The widest stretch of u none covers, round the circle: the cut is in its middle.
    let (mut reach, mut cut, mut widest) = (spans[0].1, None, 0.0);
    for (lo, hi) in &spans[1..] {
        if *lo > reach && lo - reach > widest {
            (widest, cut) = (lo - reach, Some((reach + lo) / 2.0));
        }
        reach = reach.max(*hi);
    }
    let round = spans[0].0 + period - reach;
    if round > widest {
        cut = Some(((reach + spans[0].0 + period) / 2.0).rem_euclid(period));
    }
    let Some(cut) = cut else { return laid };
    laid.into_iter()
        .map(|t| {
            let mid = (t[0].0 + t[1].0 + t[2].0) / 3.0;
            let turn = if mid.rem_euclid(period) < cut.rem_euclid(period) { period } else { 0.0 };
            let base = mid - mid.rem_euclid(period);
            t.map(|q| P2(q.0 - base + turn, q.1))
        })
        .collect()
}

/// The survey areas of the file, on the elements made of their hosts (`origin`), each made with its host's id for its GUID and
/// no outline yet, which [`settle`] gives it: put in `origin` and `made` under its annotation, so it takes its GlobalId and its
/// values of the project's parameters, and in `from`. What was left out is said in `skipped`; each annotation read is marked in
/// `seen`.
pub(super) fn read(
    c: &Context,
    m: &mut Model,
    skipped: &mut Vec<String>,
    seen: &mut HashSet<u64>,
    from: &mut HashMap<Id, String>,
    (origin, made): (&mut HashMap<u64, Id>, &mut HashMap<u64, Vec<Id>>),
) -> Vec<Read> {
    let r = c.r;
    let e = |id: u64| r.get(id);
    let named = |name: &'static str| c.ids.iter().copied().filter(move |id| e(*id).is_some_and(|x| x.name == name));
    let rels: Vec<u64> = named("IFCRELDEFINESBYPROPERTIES").collect();
    let sets = super::PropertySets::read(r, &rels, &[crate::ifc::SURVEY_SET]);
    let mut out = Vec::new();
    if sets.products().next().is_none() {
        return out;
    }
    // What each area measured when it went out, m².
    let mut measured: HashMap<u64, HashMap<String, f64>> = HashMap::new();
    for rel in rels.iter().filter_map(|id| e(*id)) {
        let Some(set) =
            r.at(rel.args.get(5)).filter(|x| x.name == "IFCELEMENTQUANTITY" && text(x.args.get(2)) == Some(crate::ifc::SURVEY_QUANTITIES))
        else {
            continue;
        };
        for product in refs(rel.args.get(4)).into_iter().filter(|p| sets.has(*p)) {
            measured.entry(product).or_insert_with(|| {
                refs(set.args.get(5))
                    .into_iter()
                    .filter_map(e)
                    .filter_map(|q| Some((text(q.args.first())?.to_string(), real(q.args.get(3))?)))
                    .collect()
            });
        }
    }
    let mut hosts: HashMap<u64, u64> = HashMap::new();
    for rel in named("IFCRELASSIGNSTOPRODUCT").filter_map(e) {
        let Some(host) = reference(rel.args.get(6)) else { continue };
        for x in refs(rel.args.get(4)) {
            hosts.entry(x).or_insert(host);
        }
    }
    // Every annotation is called Survey Area: each by its GlobalId too.
    let who = |id: u64| {
        e(id).map_or_else(
            || format!("#{id}"),
            |x| {
                let name = text(x.args.get(2)).map_or_else(String::new, |n| format!(" '{n}'"));
                let global = text(x.args.first()).map_or_else(String::new, |g| format!(" {g}"));
                format!("{} #{id}{name}{global}", x.name)
            },
        )
    };
    let mut annotations: Vec<u64> = sets.products().filter(|id| e(*id).is_some_and(|x| x.name == "IFCANNOTATION")).collect();
    annotations.sort_unstable();
    for id in annotations {
        seen.insert(id);
        let property = |name: &str| sets.said(id, name);
        let said = |name: &str| property(name).filter(|p| p.name == "IFCPROPERTYSINGLEVALUE").map(|p| p.args.get(2));
        let words = |name: &str| said(name).and_then(text);
        let name = who(id);
        let mut leave = |why: String| skipped.push(format!("{name}: {why}"));
        let measured = measured.remove(&id).unwrap_or_default();
        let kind = if property(SURVEY_OBSERVATION_TYPE).is_some() {
            if words(SURVEY_OBSERVATION_TYPE) != Some(SURVEY_OPEN_CRACK) {
                leave("its ObservationType is unknown or invalid".into());
                continue;
            }
            if property("Depth").is_some() {
                leave("a crack cannot have area depth".into());
                continue;
            }
            match crack_data(r, property) {
                Ok(crack) => SurveyKind::Crack(crack),
                Err(why) => {
                    leave(why);
                    continue;
                }
            }
        } else {
            match words("Kind") {
                None | Some("Survey Area") => SurveyKind::Area,
                Some("Crack")
                    if e(id).is_some_and(|x| text(x.args.get(4)) == Some("SurveyArea") && matches!(x.args.get(6), Some(V::Null)))
                        && ["GrossArea", "CutArea", "NetArea", "Perimeter"].iter().all(|field| measured.get(*field) == Some(&0.0)) =>
                {
                    leave("ambiguous legacy Crack annotation: no shape and zero area and perimeter; it could be an open crack or a closed item".into());
                    continue;
                }
                Some(k) => SurveyKind::Item(line(k)),
            }
        };
        let Some(face_word) = words("Face") else {
            leave("it says no face of its host".into());
            continue;
        };
        let Some(face) = face_named(face_word) else {
            leave(format!("its face `{face_word}` isn't one BIMCraft knows"));
            continue;
        };
        let Some(&host_step) = hosts.get(&id) else {
            leave("it is assigned to no host".into());
            continue;
        };
        let Some(host) = origin.get(&host_step).copied().filter(|h| m.elements.get(*h).is_some()) else {
            leave(format!("its host {} didn't come in", who(host_step)));
            continue;
        };
        let category = m.elements.get(host).map(Element::category).unwrap_or_default();
        if !face.of(category) {
            leave(format!("its host {} came in as a {category}, which has no {} face", who(host_step), face.name()));
            continue;
        }
        let mut notes = Vec::new();
        let condition = words("Condition").map(|t| Decay::named(t).unwrap_or_else(|| Decay::Custom(line(t))));
        let severity = match said("Severity").and_then(real) {
            None => None,
            Some(n) if n.fract() == 0.0 && (f64::from(*SEVERITY.start())..=f64::from(*SEVERITY.end())).contains(&n) => Some(n as u8),
            Some(n) => {
                notes.push(format!("its severity {n} isn't 1 to 5, left out"));
                None
            }
        };
        let depth = match said("Depth").and_then(|v| r.len(v)) {
            None => None,
            Some(d) if d > 0.0 && d <= MAX_COORD => Some(d),
            Some(d) => {
                notes.push(format!("its depth {d} mm isn't a length over 0, left out"));
                None
            }
        };
        let survey = words("Campaign").map(line).filter(|n| !n.is_empty()).and_then(|campaign| {
            if m.surveys.contains_key(&campaign) {
                return Some(campaign);
            }
            let date = words("CampaignDate").unwrap_or_default();
            let method =
                words("CampaignMethod").map_or_else(Method::default, |t| Method::named(t).unwrap_or_else(|| Method::Custom(line(t))));
            let mut s = Survey { date: date.to_string(), method };
            if !s.date.is_empty() && !crate::survey_area::is_date(&s.date) {
                notes.push(format!("its campaign's date `{}` isn't a day as YYYY-MM-DD, left out", s.date));
                s.date.clear();
            }
            let fits = m.surveys.len() < MAX_SURVEYS;
            match s.check(&campaign).and(if fits { Ok(()) } else { Err(format!("the project holds {MAX_SURVEYS} surveys")) }) {
                Ok(()) => {
                    m.surveys.insert(campaign.clone(), s);
                    Some(campaign)
                }
                Err(why) => {
                    notes.push(format!("its campaign was left out: {why}"));
                    None
                }
            }
        });
        let area = SurveyArea {
            host: Guid::of_id(host),
            source_linework: None,
            face,
            kind,
            outline: Vec::new(),
            holes: Vec::new(),
            condition,
            severity,
            description: said("Description").and_then(raw).map(note).unwrap_or_default(),
            intervention: said("Intervention").and_then(raw).map(note).unwrap_or_default(),
            depth,
            survey,
            photos: Vec::new(),
            params: BTreeMap::new(),
        };
        let new = m.insert(Element::SurveyArea(area));
        origin.entry(id).or_insert(new);
        made.entry(id).or_default().push(new);
        from.insert(new, name.clone());
        out.push(Read { id: new, step: id, name, outline: said("Outline").and_then(raw).map(|t| outline_said(t, r.mm)), measured, notes });
    }
    out
}

/// The outlines of the areas [`read`] made, now that their hosts have their GUIDs and their openings: `Outline`'s where it
/// keeps an outline's rules, checked against the shape, else the shape's on the face. An area with none is taken out of `m`
/// and said in `skipped`, as everything the import has to say of it.
pub(super) fn settle(r: &Reader, m: &mut Model, areas: Vec<Read>, skipped: &mut Vec<String>, from: &mut HashMap<Id, String>) {
    let mut budget = MAX_CHECKS;
    for Read { id, step, name, outline, measured, mut notes } in areas {
        let Some(Element::SurveyArea(mut area)) = m.elements.get(id).cloned() else { continue };
        let chart = m.face_chart(area.host, area.face);
        let is_crack = matches!(area.kind, SurveyKind::Crack(_));
        let mut leave = |m: &mut Model, notes: Vec<String>, why: String| {
            m.elements.remove(id);
            from.remove(&id);
            skipped.push(format!("{name}: {why}"));
            skipped.extend(notes.into_iter().map(|n| format!("{name}: {n}")));
        };
        // A top's or a bottom's `Outline` is in the file's world plan. As with its shape, undo the site's placement
        // before shifting it near the origin. Side face coordinates are already local to the face.
        let plan = matches!(area.face, FaceId::Top | FaceId::Bottom);
        let in_model = |ring: Vec<P2>| {
            if plan { ring.into_iter().map(|q| r.flat(r.base.at([q.0, q.1, 0.0]))).collect() } else { ring }
        };
        let drawn = match outline {
            Some(Ok((outline, holes))) => {
                let mut candidate = area.clone();
                (candidate.outline, candidate.holes) = (in_model(outline), holes.into_iter().map(in_model).collect());
                match crate::survey_area::check(m, "it", &candidate) {
                    Ok(()) => Some(candidate),
                    Err(why) => {
                        let kind = if is_crack { "a crack" } else { "an area" };
                        notes.push(format!("its Outline isn't one {kind} may have ({})", why.trim_start_matches("it: ")));
                        None
                    }
                }
            }
            Some(Err(why)) => {
                notes.push(why);
                None
            }
            None => None,
        };
        if is_crack {
            let Some(crack) = drawn else {
                leave(m, notes, "it has no usable Outline for an open crack".into());
                continue;
            };
            if let Some(chart) = &chart {
                let length = chart.path_length(&crack.outline);
                if let Some(written) = measured.get("Length").map(|n| n * r.mm).filter(|n| (n - length).abs() > TOLERANCE) {
                    notes.push(format!("its Length in the file is {written:.3} mm, it measures {length:.3} mm on its host as it came in"));
                }
            } else {
                notes.push(format!("its host has no {} face as it came in, so its length could not be measured", crack.face.name()));
            }
            if let Some(slot) = m.elements.get_mut(id) {
                *slot = Element::SurveyArea(crack);
            }
            skipped.extend(notes.into_iter().map(|n| format!("{name}: {n}")));
            continue;
        }
        let shape = r.get(step).map(|x| triangles(r, x));
        let from_outline = drawn.is_some();
        match drawn {
            Some(candidate) => {
                // Its net patch on the face, as its host came in, against the file's shape.
                match (&chart, &shape) {
                    (None, _) => notes.push(format!(
                        "its host has no {} face as it came in, so its outline wasn't checked against its shape",
                        area.face.name()
                    )),
                    (_, Some(None)) => {
                        notes.push(format!("its shape has more than {MAX_SHAPE} faces, so its outline wasn't checked against it"))
                    }
                    (Some(ch), Some(Some(theirs))) => {
                        // Its corners and the shape's, each within a millimetre of the other; and, since a hole one has and the
                        // other hasn't has its corners in the other's patch, as much area, to a millimetre along its edges.
                        let ours = crate::survey_area::ifc_patch(&candidate, ch);
                        let edges = ch.length(&candidate.outline) + candidate.holes.iter().map(|h| ch.length(h)).sum::<f64>();
                        let (a, b) = (area3(&ours), area3(theirs));
                        let same_area = (a - b).abs() <= TOLERANCE * edges.max(1.0);
                        match alike(&ours, theirs, &mut budget) {
                            Some(true) if same_area => {}
                            Some(_) => notes.push(format!(
                                "its outline's net patch on its face ({a:.0} mm²) is more than {TOLERANCE} mm from its shape in the \
                                 file ({b:.0} mm²); the outline is kept"
                            )),
                            None if !same_area => notes.push(format!(
                                "its outline's net patch on its face ({a:.0} mm²) isn't its shape's in the file ({b:.0} mm²); the \
                                 outline is kept"
                            )),
                            None => notes.push(
                                "its shape is more than the import checks, so its outline was checked against it by area only".into(),
                            ),
                        }
                    }
                    (Some(_), None) => {}
                }
                area = candidate;
            }
            None => {
                let rebuilt = match (&chart, &shape) {
                    (Some(ch), Some(Some(tris))) => {
                        let flat: Vec<[P2; 3]> = tris.iter().map(|t| t.map(|p| ch.uv(p))).collect();
                        let flat = match ch.period() {
                            Some(period) => unwrapped(flat, period),
                            None => flat,
                        };
                        outline_of(rings_of(&flat))
                    }
                    _ => None,
                };
                let Some((outline, holes, apart)) = rebuilt else {
                    let why = if notes.is_empty() {
                        "it has no outline: no Outline, and no shape on its host's face"
                    } else {
                        "it has no outline: no Outline it may have, and no shape on its host's face"
                    };
                    leave(m, notes, why.into());
                    continue;
                };
                (area.outline, area.holes) = (outline, holes);
                if let Err(why) = crate::survey_area::check(m, "it", &area) {
                    leave(
                        m,
                        notes,
                        format!("its outline rebuilt from its shape isn't one an area may have ({})", why.trim_start_matches("it: ")),
                    );
                    continue;
                }
                notes.push(
                    if notes.is_empty() { "it has no Outline" } else { "so" }.to_string()
                        + ": its outline is its shape on the face, with what openings cut out of it as holes and without what lay \
                           off the face",
                );
                if apart > 0 {
                    notes.push(format!("{apart} pieces of its shape apart from the largest were left out"));
                }
            }
        }
        // What it measured when it went out, only checked: it measures itself where its host stands now. Not where its
        // outline is its shape: there what openings cut out is holes, and its gross area its net.
        if from_outline {
            let now = m.survey_resolved_on(&area, chart.as_ref());
            let slack = TOLERANCE * now.perimeter.max(1.0) / 1e6;
            for (field, value) in [("GrossArea", now.area / 1e6), ("NetArea", now.net / 1e6)] {
                if let Some(then) = measured.get(field).filter(|then| (*then - value).abs() > slack) {
                    notes.push(format!("its {field} in the file is {then:.6} m², it measures {value:.6} m² on its host as it came in"));
                }
            }
        }
        if let Some(slot) = m.elements.get_mut(id) {
            *slot = Element::SurveyArea(area);
        }
        skipped.extend(notes.into_iter().map(|n| format!("{name}: {n}")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shapes_rings_come_back_whole_where_a_triangle_meets_another_mid_edge() {
        // A square with a square hole, in triangles of which one meets two others along its long edge (a T junction).
        let p = |x: f64, y: f64| P2(x, y);
        let tris = [
            [p(0., 0.), p(10., 0.), p(10., 2.)],
            [p(0., 0.), p(10., 2.), p(2., 2.)],
            [p(0., 0.), p(2., 2.), p(0., 10.)],
            [p(2., 2.), p(2., 8.), p(0., 10.)],
            [p(10., 2.), p(10., 10.), p(8., 8.)],
            [p(10., 2.), p(8., 8.), p(8., 2.)],
            [p(0., 10.), p(2., 8.), p(5., 8.)],
            [p(5., 8.), p(8., 8.), p(10., 10.)],
            [p(0., 10.), p(5., 8.), p(10., 10.)],
        ];
        let (outline, holes, apart) = outline_of(rings_of(&tris)).unwrap();
        assert_eq!(apart, 0);
        assert!((geom::area(&outline).abs() - 100.0).abs() < 1e-9, "{outline:?}");
        assert_eq!(outline.len(), 4, "{outline:?}");
        assert_eq!(holes.len(), 1, "{holes:?}");
        assert!((geom::area(&holes[0]).abs() - 36.0).abs() < 1e-9, "{holes:?}");
    }

    #[test]
    fn faces_read_back_as_listings_name_them() {
        for f in [FaceId::Exterior, FaceId::Interior, FaceId::Start, FaceId::End, FaceId::Top, FaceId::Bottom, FaceId::Side(3)] {
            assert_eq!(face_named(&f.name()), Some(f));
        }
        assert_eq!(face_named("side x"), None);
        assert_eq!(face_named("north"), None);
    }

    #[test]
    fn an_outline_property_is_read_strictly() {
        assert_eq!(outline_said(r#"{"outline":[[0,0],[1,0],[1,1]]}"#, 1000.0).unwrap().0[2], P2(1000.0, 1000.0), "in the file's unit");
        assert!(outline_said(r#"{"outline":[[0,0],[1,0]],"extra":1}"#, 1.0).is_err());
        assert!(outline_said(&"[".repeat(MAX_OUTLINE + 1), 1.0).unwrap_err().contains("longer than"));
        assert!(outline_said("not json", 1.0).is_err());
        assert!(outline_said(r#"{"outline":[[0,"a"]]}"#, 1.0).is_err());
    }

    #[test]
    fn a_patch_across_where_u_starts_again_is_laid_out_whole() {
        // On a column 1000 round, a patch from u 900 to 1100: triangles on both sides of where u comes back to 0.
        let p = |u: f64, v: f64| P2(u, v);
        let tris = vec![
            [p(900., 0.), p(1000., 0.), p(1000., 10.)],
            [p(900., 0.), p(1000., 10.), p(900., 10.)],
            [p(0., 0.), p(100., 0.), p(100., 10.)],
            [p(0., 0.), p(100., 10.), p(0., 10.)],
        ];
        let (outline, holes, apart) = outline_of(rings_of(&unwrapped(tris, 1000.0))).unwrap();
        assert_eq!((holes.len(), apart), (0, 0), "{outline:?}");
        assert!((geom::area(&outline).abs() - 2000.0).abs() < 1e-6, "{outline:?}");
        let (lo, hi) = outline.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| (l.min(q.0), h.max(q.0)));
        assert!((hi - lo - 200.0).abs() < 1e-6, "one patch 200 wide, not the whole way round: {lo}..{hi}");
    }

    #[test]
    fn a_point_is_as_far_from_a_triangle_as_from_its_nearest_point() {
        let t = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        assert!((distance([2.0, 2.0, 3.0], t) - 3.0).abs() < 1e-12, "over its inside");
        assert!((distance([-3.0, -4.0, 0.0], t) - 5.0).abs() < 1e-12, "past a corner");
        assert!((distance([5.0, -2.0, 0.0], t) - 2.0).abs() < 1e-12, "past an edge");
        assert!((distance([10.0, 10.0, 0.0], t) - 50f64.sqrt()).abs() < 1e-12, "past the long edge");
    }
}
