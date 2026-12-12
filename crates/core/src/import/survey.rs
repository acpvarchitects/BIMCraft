//! Survey areas and drawn items back in from IFC: the `IfcAnnotation`s BIMCraft writes them as (`ifc::SURVEY_SET`), each
//! related to the product of its host by an `IfcRelAssignsToProduct`. An area comes back on the face of what that product came
//! in as: its outline and holes from its set's `Outline`, which its shape on the face is checked against, or, in a file that
//! has no `Outline`, rebuilt from that shape, the net patch, mapped back onto the face. Its campaign comes back as a survey of
//! the project. What it measured when it went out is only checked, never kept: the area measures itself where its host stands.
//! An area whose host didn't come in, whose face its host hasn't, or that has no outline is left out and said; a value of its set
//! that breaks a rule is left out of it and said. Photos never come back: the export doesn't write them.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::decay::Decay;
use crate::face::{Chart, FaceId};
use crate::geom::{self, P2};
use crate::model::{Element, Guid, Id, MAX_POINTS, Model};
use crate::step::Entity;
use crate::survey_area::{MAX_NOTE, MAX_SURVEYS, Method, SEVERITY, Survey, SurveyArea, SurveyKind};
use crate::view3d::P3;

use super::{Reader, clip, real, reference, refs, text};

/// How far an outline's net shape on its face may be from the shape the file gives it, mm along its edges, before the import
/// says so.
const TOLERANCE: f64 = 1.0;

/// The most triangles of an area's shape an import reads.
const MAX_SHAPE: usize = 100_000;

/// What the import brings in of survey areas, and what it needs of the rest of it.
pub(super) struct Context<'r, 'a> {
    pub r: &'r Reader<'a>,
    pub ids: &'r [u64],
    /// The element made of each product of the file.
    pub origin: &'r HashMap<u64, Id>,
    pub seed: u64,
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

/// A note as an area may hold it: up to [`MAX_NOTE`] characters, no control characters but line breaks and tabs.
fn note(t: &str) -> String {
    t.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').take(MAX_NOTE).collect()
}

/// One line of up to [`MAX_TEXT`] characters.
fn line(t: &str) -> String {
    clip(&t.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The outline and holes an `Outline` property holds: JSON, `{"outline": [[u, v], …], "holes": [[[u, v], …], …]}`.
fn outline_said(t: &str) -> Result<(Vec<P2>, Vec<Vec<P2>>), String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Said {
        outline: Vec<P2>,
        #[serde(default)]
        holes: Vec<Vec<P2>>,
    }
    let said: Said = serde_json::from_str(t).map_err(|e| format!("its Outline isn't an outline and holes: {e}"))?;
    let points = said.outline.len() + said.holes.iter().map(Vec::len).sum::<usize>();
    if points > MAX_POINTS {
        return Err(format!("its Outline has {points} points, past {MAX_POINTS}"));
    }
    if said.outline.iter().chain(said.holes.iter().flatten()).any(|p| !(p.0.is_finite() && p.1.is_finite())) {
        return Err("its Outline has a point that isn't a number".into());
    }
    Ok((said.outline, said.holes))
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

/// The triangles of annotation `x`'s shape, in model coordinates.
fn triangles(r: &Reader, x: &Entity) -> Vec<[P3; 3]> {
    let frame = r.frame(x);
    let mut faces = Vec::new();
    for (_, items) in r.reps(x) {
        for item in items {
            r.faces(item, 0, &mut faces);
            if faces.len() > MAX_SHAPE {
                return Vec::new();
            }
        }
    }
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
        .collect()
}

/// The area of triangles in space, mm².
fn area3(tris: &[[P3; 3]]) -> f64 {
    tris.iter()
        .map(|[a, b, c]| {
            let n = crate::view3d::cross(crate::view3d::sub(*b, *a), crate::view3d::sub(*c, *a));
            crate::view3d::dot(n, n).sqrt() / 2.0
        })
        .sum()
}

/// The survey areas of the file, on the elements made of their hosts: inserted into `m` under their annotations' GlobalIds,
/// what was left out said in `skipped`, each annotation read marked in `seen` and what each area was in `from`.
pub(super) fn read(c: &Context, m: &mut Model, skipped: &mut Vec<String>, seen: &mut HashSet<u64>, from: &mut HashMap<Id, String>) {
    let r = c.r;
    let e = |id: u64| r.get(id);
    let named = |name: &'static str| c.ids.iter().copied().filter(move |id| e(*id).is_some_and(|x| x.name == name));
    let rels: Vec<u64> = named("IFCRELDEFINESBYPROPERTIES").collect();
    let sets = super::PropertySets::read(r, &rels, &[crate::ifc::SURVEY_SET]);
    if sets.products().next().is_none() {
        return;
    }
    // What each area measured when it went out, m² and m.
    let mut measured: HashMap<u64, HashMap<&str, f64>> = HashMap::new();
    for rel in rels.iter().filter_map(|id| e(*id)) {
        let Some(set) =
            r.at(rel.args.get(5)).filter(|x| x.name == "IFCELEMENTQUANTITY" && text(x.args.get(2)) == Some(crate::ifc::SURVEY_QUANTITIES))
        else {
            continue;
        };
        let values: HashMap<&str, f64> =
            refs(set.args.get(5)).into_iter().filter_map(e).filter_map(|q| Some((text(q.args.first())?, real(q.args.get(3))?))).collect();
        for product in refs(rel.args.get(4)).into_iter().filter(|p| sets.has(*p)) {
            measured.entry(product).or_insert_with(|| values.clone());
        }
    }
    let mut hosts: HashMap<u64, u64> = HashMap::new();
    for rel in named("IFCRELASSIGNSTOPRODUCT").filter_map(e) {
        let Some(host) = reference(rel.args.get(6)) else { continue };
        for x in refs(rel.args.get(4)) {
            hosts.entry(x).or_insert(host);
        }
    }
    let who = |id: u64| {
        e(id).map_or_else(
            || format!("#{id}"),
            |x| format!("{} #{id}{}", x.name, text(x.args.get(2)).map_or_else(String::new, |n| format!(" '{n}'"))),
        )
    };
    let mut charts: HashMap<(Guid, FaceId), Option<Chart>> = HashMap::new();
    let mut annotations: Vec<u64> = sets.products().filter(|id| e(*id).is_some_and(|x| x.name == "IFCANNOTATION")).collect();
    annotations.sort_unstable();
    for id in annotations {
        let Some(x) = e(id) else { continue };
        seen.insert(id);
        let said = |name: &str| sets.said(id, name).filter(|p| p.name == "IFCPROPERTYSINGLEVALUE").map(|p| p.args.get(2));
        let words = |name: &str| said(name).and_then(text);
        let name = who(id);
        let mut leave = |why: String| skipped.push(format!("{name}: {why}"));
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
        let Some(host) = c.origin.get(&host_step).copied().filter(|h| m.elements.get(*h).is_some()) else {
            leave(format!("its host {} didn't come in", who(host_step)));
            continue;
        };
        let category = m.elements.get(host).map(Element::category).unwrap_or_default();
        if !face.of(category) {
            leave(format!("its host {} came in as a {category}, which has no {} face", who(host_step), face.name()));
            continue;
        }
        let host_guid = m.guid(host);
        let chart = charts.entry((host_guid, face)).or_insert_with(|| m.face_chart(host_guid, face)).clone();
        // Its shape on the face, in the face's (u, v).
        let tris = triangles(r, x);
        let flat: Vec<[P2; 3]> = chart.as_ref().map_or_else(Vec::new, |ch| tris.iter().map(|t| t.map(|p| ch.uv(p))).collect());
        let mut notes = Vec::new();
        let drawn = match words("Outline").map(outline_said) {
            Some(Ok(drawn)) => Some(drawn),
            Some(Err(why)) => {
                notes.push(why);
                None
            }
            None => None,
        };
        let (outline, holes) = match drawn {
            Some((outline, holes)) => {
                // Its net shape on the face, as it is now, against the file's.
                if let Some(ch) = chart.as_ref().filter(|_| !tris.is_empty()) {
                    let ours = ch.measure(&outline, &holes).net();
                    let theirs = area3(&tris);
                    let edge = ch.length(&outline) + holes.iter().map(|h| ch.length(h)).sum::<f64>();
                    if (ours - theirs).abs() > TOLERANCE * edge.max(1.0) {
                        notes.push(format!(
                            "its outline's net area on its face, {:.0} mm², isn't its shape's in the file, {:.0} mm²; the outline is kept",
                            ours, theirs
                        ));
                    }
                }
                (outline, holes)
            }
            None => match outline_of(rings_of(&flat)) {
                Some((outline, holes, apart)) => {
                    notes.push(
                        "it has no Outline: its outline is its shape on the face, without what openings cut out of it or what lay off the face"
                            .into(),
                    );
                    if apart > 0 {
                        notes.push(format!("{apart} pieces of its shape apart from the largest were left out"));
                    }
                    (outline, holes)
                }
                None => {
                    let why = notes.first().map_or("no Outline", String::as_str);
                    leave(format!("it has no outline: {why}, and no shape on its host's face"));
                    continue;
                }
            },
        };
        let kind = match words("Kind") {
            None | Some("Survey Area") => SurveyKind::Area,
            Some(k) => SurveyKind::Item(line(k)),
        };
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
            Some(d) if d > 0.0 && d <= crate::model::MAX_COORD => Some(d),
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
            host: host_guid,
            face,
            kind,
            outline,
            holes,
            condition,
            severity,
            description: words("Description").map(note).unwrap_or_default(),
            intervention: words("Intervention").map(note).unwrap_or_default(),
            depth,
            survey,
            photos: Vec::new(),
            params: BTreeMap::new(),
        };
        // What it measured when it went out, only checked: it measures itself where its host stands now.
        if let Some(q) = measured.get(&id) {
            let now = m.survey_resolved_on(&area, chart.as_ref());
            let slack = TOLERANCE * now.perimeter.max(1.0) / 1e6;
            for (field, value) in [("GrossArea", now.area / 1e6), ("NetArea", now.net / 1e6)] {
                if let Some(then) = q.get(field).filter(|then| (*then - value).abs() > slack) {
                    notes.push(format!("its {field} in the file is {then:.6} m², it measures {value:.6} m² on its host as it came in"));
                }
            }
        }
        let new = m.fresh_id();
        let wanted = text(x.args.first()).and_then(crate::ifc::expand).map(Guid::from_u128).filter(|g| g.pending().is_none());
        let guid = wanted.filter(|g| m.elements.get(*g).is_none()).unwrap_or_else(|| Guid::seeded(c.seed, new));
        if let Err(why) = m.elements.insert_as(new, guid, Element::SurveyArea(area)) {
            leave(why);
            continue;
        }
        from.insert(new, name.clone());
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
        assert!(outline_said(r#"{"outline":[[0,0],[1,0],[1,1]]}"#).is_ok());
        assert!(outline_said(r#"{"outline":[[0,0],[1,0]],"extra":1}"#).is_err());
        assert!(outline_said("not json").is_err());
        assert!(outline_said(r#"{"outline":[[0,"a"]]}"#).is_err());
    }
}
