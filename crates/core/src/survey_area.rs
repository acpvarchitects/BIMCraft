//! Survey areas and drawn items, for the recording of historic buildings (HBIM): a closed outline on one face of a wall,
//! a floor, a ceiling, a roof or a column, with what a condition survey says of it (its decay, how bad, what to do), or a
//! stone, a brick, a painting or an ornament drawn on a face to be counted. Both are one element, a [`SurveyArea`], with a
//! [`SurveyKind`].
//!
//! An area holds its host (by GUID), which face of it ([`FaceId`]) and its outline in that face's own coordinates, `(u, v)`
//! in millimetres ([`crate::face`]), never a shape in space: [`Model::survey_resolved`] works out where it is, what it
//! measures (on the true surface, developed on a curved wall), what the openings cutting it take out and the volume of
//! its depth, each time it is asked, so it follows its host moved, lengthened, retyped or thickened with nothing stored to
//! go stale. An outline that falls off its face, wholly or in part (the wall shortened under it, a side of a floor gone),
//! keeps its data and is in conflict ([`Resolved::conflict`]), never dropped. Drawing one changes nothing of its host.
//!
//! A survey (a campaign: its name, its date, its method) is a library entry of the project ([`Survey`], `Model::surveys`,
//! by name), which an area names: one campaign is shared by every area it found, it has an id and a GUID as any entry,
//! renaming it renames it everywhere, and a file holds an area's campaign by its GUID.
//!
//! Photos are links to files beside the project, never held in it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::decay::Decay;
use crate::face::{Chart, FaceId, Measure};
use crate::geom::{self, P2};
use crate::model::{Guid, MAX_COORD, MAX_POINTS, MAX_TEXT, Model};
use crate::view3d::P3;

pub(crate) mod decay_summary;
pub mod parts;
mod seen;
pub use seen::Seen;
pub(crate) use seen::{Frame, inside};

/// The lowest and highest a decay's severity goes: 1, slight, to 5, the worst.
pub const SEVERITY: std::ops::RangeInclusive<u8> = 1..=5;

/// How long an area's description or intervention may be, characters.
pub const MAX_NOTE: usize = 4000;

/// How many photos one area may link.
pub const MAX_PHOTOS: usize = 64;

/// Built-in observation fields shared by colour fills, project compatibility and IFC import.
pub(crate) const CRACK_FIELDS: [&str; 5] = ["Crack Width", "Crack Direction", "Crack Evolution", "Observed On", "Crack Length"];

/// How many surveys a project may hold.
pub const MAX_SURVEYS: usize = 1000;

/// How much of an outline may lie off its face before it is in conflict, mm² (a hair's breadth along a long edge), or
/// this share of its area, whichever is more: what a round top laid out as a polygon misses of its circle.
pub const OFF_FACE: f64 = 1.0;
pub const OFF_SHARE: f64 = 1e-4;

/// What an area is: a survey area, the default, or an item drawn on the face to be counted, of a category of the
/// project's words (`stone`, `brick`, `painting`, `ornament`…). In files and commands `"area"` or `{"item": category}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurveyKind {
    #[default]
    Area,
    Item(String),
    Crack(Crack),
}

/// One observation on an open path. The observation can postdate the campaign.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Crack {
    pub width_mm: Option<f64>,
    pub direction: Option<String>,
    pub evolution: Option<String>,
    pub observed_on: Option<String>,
}

impl SurveyKind {
    pub fn is_area(&self) -> bool {
        *self == SurveyKind::Area
    }

    /// As listings and schedules show it: `Survey Area`, or the item's category.
    pub fn label(&self) -> &str {
        match self {
            SurveyKind::Area => "Survey Area",
            SurveyKind::Item(c) => c,
            SurveyKind::Crack(_) => bimcraft_i18n::msg!("Crack"),
        }
    }
}

/// How a survey was made.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// By eye, on site.
    #[default]
    Visual,
    /// By a thermal camera.
    Thermography,
    /// From a laser scan or photogrammetry.
    Scan,
    /// Another, in the project's own words.
    Custom(String),
}

impl Method {
    pub const NAMED: [Method; 3] = [Method::Visual, Method::Thermography, Method::Scan];

    pub fn label(&self) -> &str {
        match self {
            Method::Visual => "visual",
            Method::Thermography => "thermography",
            Method::Scan => "scan",
            Method::Custom(t) => t,
        }
    }

    /// One the list names, by its word in any case; else none.
    pub fn named(text: &str) -> Option<Method> {
        let t = text.trim().to_ascii_lowercase();
        Method::NAMED.into_iter().find(|m| m.label() == t)
    }
}

/// A survey campaign: when (`date`, `YYYY-MM-DD`, or empty for not said) and how it was made. Its name is its key in
/// `Model::surveys`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Survey {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    #[serde(default)]
    pub method: Method,
}

impl Survey {
    /// What's wrong with survey `name`, if anything.
    pub fn check(&self, name: &str) -> Result<(), String> {
        if name.trim().is_empty() || name.chars().count() > MAX_TEXT || name.chars().any(char::is_control) {
            return Err(format!("survey `{name}`: a name is one line of 1 to {MAX_TEXT} characters"));
        }
        if !self.date.is_empty() && !is_date(&self.date) {
            return Err(format!("survey `{name}`: its date `{}` is a day as YYYY-MM-DD", self.date));
        }
        if let Method::Custom(t) = &self.method
            && (t.trim().is_empty() || t.chars().count() > MAX_TEXT || t.chars().any(char::is_control))
        {
            return Err(format!("survey `{name}`: a method of its own is one line of 1 to {MAX_TEXT} characters"));
        }
        Ok(())
    }
}

/// Whether `t` is a day of the calendar as `YYYY-MM-DD`.
pub fn is_date(t: &str) -> bool {
    let b = t.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| t.get(r).filter(|s| s.bytes().all(|c| c.is_ascii_digit())).and_then(|s| s.parse::<u32>().ok());
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else { return false };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&d)
}

/// A survey area or a drawn item: a closed outline, with holes, on face `face` of element `host`, in that face's `(u, v)`,
/// and what the survey says of it. Its place and its quantities are its host's, worked out when asked for (the module's
/// notes).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurveyArea {
    /// The element it is drawn on: a wall, a floor, a ceiling, a roof or a column ([`FaceId::HOSTS`]). It goes when its
    /// host does.
    pub host: Guid,
    /// The drawing this item was recorded from. Its GUID remains as provenance if the drawing is deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_linework: Option<Guid>,
    pub face: FaceId,
    #[serde(default, skip_serializing_if = "SurveyKind::is_area")]
    pub kind: SurveyKind,
    /// Face coordinates (u, v) in mm. Cracks are open paths. Other outlines are closed rings.
    pub outline: Vec<P2>,
    /// Rings inside it left out of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<P2>>,
    /// How it has decayed (one of the 26 terms, or the project's own).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<Decay>,
    /// How badly: 1 (slight) to 5 (the worst) ([`SEVERITY`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<u8>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// What is to be done to it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub intervention: String,
    /// How deep it goes into its host, mm, which gives it a volume.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
    /// The survey that found it, by name ([`Survey`]; its GUID in a file).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub survey: Option<String>,
    /// Photos of it: paths of files beside the project, relative to its folder, never held in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub photos: Vec<String>,
    /// Its values of the project's parameters, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, serde_json::Value>,
}

/// An area as its host stands now ([`Model::survey_resolved`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    /// Its outline and holes in space, mm, points along a curve close enough to follow it; none where its face is gone.
    pub outline: Vec<P3>,
    pub holes: Vec<Vec<P3>>,
    /// Its area on the face (the true surface, developed on a curved wall), openings and all, mm².
    pub area: f64,
    /// What the openings cutting it take out of that, mm².
    pub cut: f64,
    /// Its area less what openings take out, mm².
    pub net: f64,
    /// The share of its area openings take out, 0 to 1.
    pub cut_share: f64,
    /// How long its outline and its holes are on the face (the true surface, developed on a curved wall, along the slope),
    /// mm; openings don't change it. 0 where its face is gone.
    pub perimeter: f64,
    /// Its net area by its depth, mm³, when it has one.
    pub volume: Option<f64>,
    /// How much lies off the face, mm² in `(u, v)`, excluding strips trimmed by wall joins.
    pub outside: f64,
    /// What's wrong with where it is, when anything is: off its face, wholly or in part, or a face its host no longer has.
    /// It keeps its data whatever this says.
    pub conflict: Option<String>,
}

/// The longest a chord along a curved face may be, mm, as an outline is followed in space.
const STEP: f64 = 100.0;

impl Model {
    /// Area `a` as its host stands now: where it is, what it measures and whether it is in conflict ([`Resolved`]).
    pub fn survey_resolved(&self, a: &SurveyArea) -> Resolved {
        self.survey_resolved_on(a, self.face_chart(a.host, a.face).as_ref())
    }

    /// [`Model::survey_resolved`] on `chart`, its host's face as [`Model::face_chart`] gave it: what a listing or a schedule
    /// of many areas on a few faces asks, working each face out once ([`crate::rooms::Rooms::chart`]).
    pub fn survey_resolved_on(&self, a: &SurveyArea, chart: Option<&Chart>) -> Resolved {
        let mut resolved = self.survey_measured_on(a, chart);
        if let Some(chart) = chart {
            resolved.outline =
                if matches!(a.kind, SurveyKind::Crack(_)) { chart.lift_path(&a.outline, STEP) } else { chart.lift(&a.outline, STEP) };
            resolved.holes = a.holes.iter().map(|h| chart.lift(h, STEP)).collect();
        }
        resolved
    }

    /// The scalar results shared by the spatial representation and the quantities listing.
    fn survey_measured_on(&self, a: &SurveyArea, chart: Option<&Chart>) -> Resolved {
        let own = (geom::area(&a.outline).abs() - a.holes.iter().map(|h| geom::area(h).abs()).sum::<f64>()).max(0.0);
        let Some(chart) = chart else {
            return Resolved {
                outline: Vec::new(),
                holes: Vec::new(),
                area: 0.0,
                cut: 0.0,
                net: 0.0,
                cut_share: 0.0,
                perimeter: 0.0,
                volume: None,
                outside: own,
                conflict: Some(format!("its host {} has no {} face now", self.shown(a.host), a.face.name())),
            };
        };
        if matches!(a.kind, SurveyKind::Crack(_)) {
            let off_face = |face: &Chart| {
                a.outline.windows(2).any(|w| {
                    let drawn: f64 = crate::face_linework::clip_segment(face, [w[0], w[1]]).iter().map(|[a, b]| a.dist(*b)).sum();
                    drawn + 1e-6 < w[0].dist(w[1])
                })
            };
            // Add back only the square end trimmed by a join. Openings still clip the path,
            // as do the original attached heights, even on a wall extended at its other end.
            let off_face = off_face(chart) && {
                let strips = self.unjoined_strips(a, chart);
                strips.is_empty() || {
                    let mut full = chart.clone();
                    full.outline.extend(strips.into_iter().map(Vec::from));
                    off_face(&full)
                }
            };
            return Resolved {
                outline: Vec::new(),
                holes: Vec::new(),
                area: 0.0,
                cut: 0.0,
                net: 0.0,
                cut_share: 0.0,
                perimeter: 0.0,
                volume: None,
                outside: 0.0,
                conflict: off_face.then(|| "the crack extends beyond its host face or across an opening".into()),
            };
        }
        let mut m: Measure = chart.measure(&a.outline, &a.holes);
        if m.outside > 1e-6 {
            m.outside = (m.outside - self.trimmed_by_joins(a, chart)).max(0.0);
        }
        let net = m.net();
        let conflict = if m.outside > OFF_FACE.max(own * OFF_SHARE) {
            Some(if m.area <= 0.0 {
                format!("it lies off its host's {} face", a.face.name())
            } else {
                format!("{:.0} mm² of it lies off its host's {} face", m.outside, a.face.name())
            })
        } else {
            None
        };
        Resolved {
            outline: Vec::new(),
            holes: Vec::new(),
            area: m.area,
            cut: m.cut,
            net,
            cut_share: if m.area > 0.0 { m.cut / m.area } else { 0.0 },
            perimeter: chart.length(&a.outline) + a.holes.iter().map(|h| chart.length(h)).sum::<f64>(),
            volume: a.depth.map(|d| net * d),
            outside: m.outside,
            conflict,
        }
    }

    /// The part inside the square-ended side but outside the joined one. It contributes no area
    /// and needs no correction by the surveyor. Clip first so a real overrun at the opposite end
    /// or beyond a sloping attachment is still reported, even on a side extended by another join.
    fn trimmed_by_joins(&self, a: &SurveyArea, chart: &Chart) -> f64 {
        let mut trimmed = 0.0;
        for square in self.unjoined_strips(a, chart) {
            let outline = within(&a.outline, &square);
            if outline.len() >= 3 {
                let holes: Vec<_> = a.holes.iter().map(|h| within(h, &square)).collect();
                trimmed += chart.measure(&outline, &holes).outside;
            }
        }
        trimmed
    }

    fn unjoined_strips(&self, a: &SurveyArea, chart: &Chart) -> Vec<[P2; 4]> {
        use crate::{face::Surface, walls};
        let (axis, off, z0) = match &chart.surface {
            Surface::Side { axis, off, z0, .. } | Surface::FacetedSide { axis, off, z0, .. } => (axis, *off, *z0),
            _ => return Vec::new(),
        };
        let Some(id) = self.elements.id(a.host) else { return Vec::new() };
        let Some(w) = self.wall(id) else { return Vec::new() };
        let index = self.wall_index();
        if ![false, true].into_iter().any(|end| walls::joined_at(self, id, end, Some(&index))) {
            return Vec::new();
        }
        // Sample attachments as on the unjoined side. Each strip is a convex clip in (u, v).
        let n = if w.attach_base.is_some() || w.attach_top.is_some() { 32 } else { 1 };
        let heights = walls::side_heights(self, w, off);
        let edge = |i| {
            let u = axis.length() * f64::from(i) / f64::from(n);
            let (lo, hi) = heights(u);
            (P2(u, lo - z0), P2(u, hi - z0))
        };
        (0..n)
            .map(|i| {
                let (p, s) = edge(i);
                let (q, r) = edge(i + 1);
                [p, q, r, s]
            })
            .collect()
    }
}

/// How far off its face a survey area is drawn in the 3D view, mm: enough that the face never shows through it at any
/// zoom, too little to be seen standing off it.
pub const LIFT: f64 = 2.0;

/// `a` cross `b`.
fn cross3(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Clip a survey ring to a convex patch in face coordinates.
fn within(p: &[P2], patch: &[P2]) -> Vec<P2> {
    let ccw = geom::area(patch) >= 0.0;
    geom::ring_edges(patch).filter(|(e, f)| e.dist(*f) > 1e-9).fold(p.to_vec(), |kept, (e, f)| {
        if kept.len() < 3 {
            return kept;
        }
        geom::clip(&kept, |q| if ccw { (f - e).cross(q - e) } else { (e - f).cross(q - f) })
    })
}

/// The convex pieces of area `a`'s outline less its holes and what the openings of its face cut out of it, in `(u, v)`,
/// each lying on one plane of its face: on a top of many slopes cut where they meet, on a curved face in strips [`STEP`] mm
/// wide, so a piece's corners lifted onto the face give a triangle that follows it. None where its outline won't
/// triangulate (it never comes to that: [`check`] holds it to a ring that doesn't cross itself).
fn pieces_on(a: &SurveyArea, chart: &Chart, trim: bool) -> Vec<Vec<P2>> {
    if matches!(a.kind, SurveyKind::Crack(_)) {
        return crate::render::face_linework::crack_stroke(chart, &a.outline);
    }
    let Ok(t) = crate::triangulation::constrained(&a.outline, &a.holes, &[], &[]) else { return Vec::new() };
    let mut pieces: Vec<Vec<P2>> =
        t.triangles.iter().map(|tri| tri.iter().filter_map(|i| t.points.get(*i).copied()).collect::<Vec<P2>>()).collect();
    if (trim || matches!(chart.surface, crate::face::Surface::Side { .. }))
        && !matches!(&chart.surface, crate::face::Surface::FacetedSide { .. })
        && !matches!(&chart.surface, crate::face::Surface::Plan { pieces, .. } if pieces.len() > 1)
    {
        if let Some(period) = chart.period() {
            let (lo, hi) = a.outline.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), q| (lo.min(q.0), hi.max(q.0)));
            let (first, last) = ((lo / period).floor(), (hi / period).floor());
            if last - first <= 64.0 {
                pieces = (first as i64..=last as i64)
                    .flat_map(|turn| pieces.iter().map(move |p| p.iter().map(|q| P2(q.0 - turn as f64 * period, q.1)).collect()))
                    .collect();
            }
        }
        let bounds: Vec<_> = chart.outline.iter().flat_map(|ring| crate::walls::convex_pieces(ring)).collect();
        pieces = pieces.iter().flat_map(|p| bounds.iter().map(|c| within(p, c))).filter(|ring| ring.len() >= 3).collect();
    }
    for o in chart.openings.iter().flat_map(|o| crate::walls::convex_pieces(o)) {
        pieces = pieces.iter().flat_map(|p| geom::subtract_convex(p, &o)).collect();
    }
    match &chart.surface {
        crate::face::Surface::Plan { pieces: planes, .. } if planes.len() > 1 => {
            let convex: Vec<Vec<P2>> = planes.iter().flat_map(|(r, _)| crate::walls::convex_pieces(r)).collect();
            pieces = pieces.iter().flat_map(|p| convex.iter().map(|c| within(p, c)).collect::<Vec<_>>()).collect();
        }
        crate::face::Surface::Side { axis, .. } if axis.arc().is_none() => {}
        crate::face::Surface::Side { .. } | crate::face::Surface::Round { .. } => {
            pieces = pieces
                .iter()
                .flat_map(|p| {
                    let (lo, hi) = p.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), q| (lo.min(q.0), hi.max(q.0)));
                    let first = (lo / STEP).floor();
                    let n = ((hi / STEP).ceil() - first).clamp(1.0, 4096.0) as usize;
                    (0..n)
                        .map(|k| {
                            let (u0, u1) = ((first + k as f64) * STEP, (first + k as f64 + 1.0) * STEP);
                            geom::clip(&geom::clip(p, |q| q.0 - u0), |q| u1 - q.0)
                        })
                        .collect::<Vec<_>>()
                })
                .collect();
        }
        _ => {}
    }
    // A shorter return can change the chord halfway up a side.
    for (n, d) in chart.chord_cuts() {
        let side = |q: P2| q.dot(n) - d;
        pieces = pieces
            .into_iter()
            .flat_map(|p| {
                if p.iter().any(|q| side(*q) < -1e-6) && p.iter().any(|q| side(*q) > 1e-6) {
                    vec![geom::clip(&p, |q| -side(q)), geom::clip(&p, side)]
                } else {
                    vec![p]
                }
            })
            .collect();
    }
    pieces.retain(|p| p.len() >= 3 && geom::area(p).abs() > 1e-6);
    pieces
}

/// The net patch on its current face, including its holes and openings through the host.
pub(crate) fn ifc_patch(a: &SurveyArea, chart: &Chart) -> Vec<[P3; 3]> {
    patch_triangles(a, chart, 0.0, true)
}

fn patch_triangles(a: &SurveyArea, chart: &Chart, lift: f64, trim: bool) -> Vec<[P3; 3]> {
    let pieces = pieces_on(a, chart, trim);
    if let crate::face::Surface::FacetedSide { axis, off, out, z0, facets, .. } = &chart.surface
        && let Some(index) = &chart.facet_index
    {
        let mut triangles = Vec::new();
        for piece in pieces {
            for i in index.overlapping_ring(&piece) {
                let (facet, plane) = &facets[i];
                let ring = within(&piece, facet);
                // Offset along the chart's outward axis. Two adjacent facets then meet at exactly the same lifted edge.
                let project = |q: P2| {
                    let xy = axis.at(q.0, off + out * (plane.at(q) + lift));
                    [xy.0, xy.1, z0 + q.1]
                };
                let Some((&origin, rest)) = ring.split_first() else { continue };
                let start = project(origin);
                for pair in rest.windows(2) {
                    let area = (pair[0] - origin).cross(pair[1] - origin);
                    if area.abs() > 1e-6 {
                        let (b, c) = (project(pair[0]), project(pair[1]));
                        triangles.push(if area * out < 0.0 { [start, b, c] } else { [start, c, b] });
                    }
                }
            }
        }
        return triangles;
    }
    let lifted = |q: P2, v: f64| {
        let (p, n) = (chart.patch_point(q, v), chart.normal(q));
        std::array::from_fn(|i| p[i] + n[i] * lift)
    };
    let mut out = Vec::new();
    for piece in pieces {
        let centre = geom::centroid(&piece);
        let corners: Vec<P3> = piece.iter().map(|q| lifted(*q, centre.1)).collect();
        if corners.iter().flatten().any(|c| !c.is_finite()) {
            continue;
        }
        // Wound to face out of the face, as a solid's outside is.
        let n = chart.normal(centre);
        for k in 1..corners.len().saturating_sub(1) {
            let (p, q, r) = (corners[0], corners[k], corners[k + 1]);
            let w = cross3(std::array::from_fn(|i| q[i] - p[i]), std::array::from_fn(|i| r[i] - p[i]));
            if trim && w.iter().map(|x| x * x).sum::<f64>() < 1e-12 {
                continue;
            }
            out.push(if w.iter().zip(n).map(|(x, y)| x * y).sum::<f64>() >= 0.0 { [p, q, r] } else { [p, r, q] });
        }
    }
    out
}

impl Model {
    /// The 3D triangles follow the host face, leaving its holes and openings out. None where the face is gone.
    pub fn survey_decal(&self, a: &SurveyArea) -> Vec<[P3; 3]> {
        // As with face linework, keep the ink just above the fill, regardless of creation order.
        let offset = if matches!(a.kind, SurveyKind::Crack(_)) { LIFT + 0.1 } else { LIFT };
        self.face_chart(a.host, a.face).map_or_else(Vec::new, |chart| patch_triangles(a, &chart, offset, false))
    }

    /// Survey area `a` as section or elevation `v` sees it, in the view's own millimetres (along its line from its start, and
    /// up): open paths for cracks, otherwise rings to fill by the non-zero rule, its outline counter-clockwise on screen and its holes and what openings cut out
    /// of it the other way. None where its face is turned away from the view (or square to it), or lies wholly before its
    /// line or past its far clip; cut at the line and the far clip where it crosses them, and to the crop where it is cropped.
    pub fn survey_in_section(&self, a: &SurveyArea, v: &crate::model::Section) -> Vec<Vec<P2>> {
        let Some(chart) = self.face_chart(a.host, a.face) else { return Vec::new() };
        if matches!(a.kind, SurveyKind::Crack(_)) {
            return crate::render::face_linework::crack_lines(&chart, &a.outline, v, self.elements.id(a.host), &[]);
        }
        let frame = seen::Frame::of(v);
        section_rings(a, &chart, v).into_iter().map(|ring| ring.into_iter().map(|p| frame.seen(p)).collect()).collect()
    }
}

/// A survey can straddle the shorter side of a mitre, or a step left by a lower neighbour. Keep its
/// editable outline intact and draw just the part on the wall. The planar graph gives one boundary per
/// visible region or hole, without strokes along the diagonals between pieces used for the 3D fill.
fn wall_rings(a: &SurveyArea, chart: &Chart) -> Option<Vec<Vec<P2>>> {
    use crate::face::Surface;
    if !matches!(chart.surface, Surface::Side { .. } | Surface::FacetedSide { .. }) {
        return None;
    }
    if chart.outline.iter().any(|wall| {
        a.outline.iter().all(|q| geom::contains(wall, *q))
            && !geom::ring_edges(wall).any(|(p, q)| {
                geom::ring_edges(&a.outline).any(|(c, d)| geom::dist_to_segment(p, c, d) <= 1e-6 || geom::crossing(p, q, c, d).is_some())
            })
    }) {
        return None;
    }
    let cuts = a.holes.iter().chain(&chart.openings);
    let edges: Vec<_> =
        chart.outline.iter().chain(std::iter::once(&a.outline)).chain(cuts.clone()).flat_map(|r| geom::ring_edges(r)).collect();
    let regions = geom::faces(&edges, 1e-6).into_iter().filter(|ring| {
        // Each directed ring walks with its region on the left. Test just inside its longest edge.
        let Some((p, q)) = geom::ring_edges(ring).max_by(|(a, b), (c, d)| a.dist(*b).total_cmp(&c.dist(*d))) else { return false };
        let at = (p + q) * 0.5 + (q - p).unit().perp() * 1e-5;
        chart.outline.iter().any(|wall| geom::contains(wall, at))
            && geom::contains(&a.outline, at)
            && !cuts.clone().any(|r| geom::contains(r, at))
    });
    Some(regions.collect())
}

/// Survey area `a` on `chart` as section or elevation `v` sees it, in space: [`Model::survey_in_section`]'s rings before
/// they are seen, each cut in space at the line, the far clip and the crop, and wound as they will be seen.
fn section_rings(a: &SurveyArea, chart: &Chart, v: &crate::model::Section) -> Vec<Vec<P3>> {
    let looking = v.looking();
    let facing = |p| {
        let n = chart.normal(p);
        -(n[0] * looking.0 + n[1] * looking.1) >= 0.05
    };
    if !facing(geom::centroid(&a.outline)) {
        return Vec::new();
    }
    let frame = seen::Frame::of(v);
    let len = v.start.dist(v.end);
    // A ring in space cut to what lies between the line and the far clip, and inside the crop: each linear in space, so
    // exact.
    let keep = |ring: Vec<P3>| -> Vec<P3> { frame.kept(ring, v.depth, v.crop.map(|c| (len, c))) };
    // On screen y runs down, so a ring counter-clockwise on screen is clockwise in the view's mm.
    let wound = |ring: Vec<P3>, outer: bool| -> Option<Vec<P3>> {
        let area = geom::area(&ring.iter().map(|p| frame.seen(*p)).collect::<Vec<_>>());
        (ring.len() >= 3 && area.abs() > 1.0).then(|| if (area < 0.0) == outer { ring } else { ring.into_iter().rev().collect() })
    };
    if let Some(clipped) = wall_rings(a, chart) {
        return clipped.iter().filter_map(|r| wound(keep(chart.lift_patch(r, STEP)), geom::area(r) > 0.0)).collect();
    }
    let mut rings = Vec::new();
    let Some(outer) = wound(keep(chart.lift_patch(&a.outline, STEP)), true) else { return Vec::new() };
    rings.push(outer);
    rings.extend(a.holes.iter().filter_map(|h| wound(keep(chart.lift_patch(h, STEP)), false)));
    // What the openings cut out of it: each convex piece of an opening clipped to its outline.
    for o in chart.openings.iter().flat_map(|o| crate::walls::convex_pieces(o)) {
        let inside = within(&a.outline, &o);
        if inside.len() >= 3 && geom::area(&inside).abs() > 1.0 {
            rings.extend(wound(keep(chart.lift_patch(&inside, STEP)), false));
        }
    }
    rings
}

/// What's wrong with a ring of an area's, if anything: 3 to [`MAX_POINTS`] points within [`MAX_COORD`], an area to it,
/// and no edge crossing another.
fn check_ring(who: &str, what: &str, ring: &[P2]) -> Result<(), String> {
    if ring.len() < 3 || ring.len() > MAX_POINTS {
        return Err(format!("{who}: its {what} is a closed ring of 3 to {MAX_POINTS} points [u, v]"));
    }
    if ring.iter().any(|q| !q.is_finite() || q.0.abs() > MAX_COORD || q.1.abs() > MAX_COORD) {
        return Err(format!("{who}: its {what}'s points are numbers within {MAX_COORD} mm"));
    }
    if let Some((_, i, _, j)) = first_crossing(&[ring]) {
        return Err(format!("{who}: its {what} crosses itself (edges {i} and {j}); draw it as a ring that doesn't"));
    }
    if geom::area(ring).abs() < 1.0 {
        return Err(format!("{who}: its {what} has no area (its points lie on a line or on one another)"));
    }
    Ok(())
}

/// The first two edges of `rings` that cross or touch, other than neighbours in one ring: each as its ring and its edge's
/// number. A sweep along x: each edge is compared with those whose span in x reaches into its own.
fn first_crossing(rings: &[&[P2]]) -> Option<(usize, usize, usize, usize)> {
    struct Edge {
        ring: usize,
        k: usize,
        a: P2,
        b: P2,
        x0: f64,
        x1: f64,
    }
    let mut edges: Vec<Edge> = rings
        .iter()
        .enumerate()
        .flat_map(|(ring, r)| {
            geom::ring_edges(r).enumerate().map(move |(k, (a, b))| Edge { ring, k, a, b, x0: a.0.min(b.0), x1: a.0.max(b.0) })
        })
        .collect();
    edges.sort_by(|p, q| p.x0.total_cmp(&q.x0));
    for (n, e) in edges.iter().enumerate() {
        for f in edges.iter().skip(n + 1).take_while(|f| f.x0 <= e.x1) {
            if e.ring == f.ring {
                let len = rings.get(e.ring).map_or(0, |r| r.len());
                let (lo, hi) = (e.k.min(f.k), e.k.max(f.k));
                if hi - lo == 1 || (lo == 0 && hi + 1 == len) {
                    continue;
                }
            }
            if e.a.1.max(e.b.1) < f.a.1.min(f.b.1) || f.a.1.max(f.b.1) < e.a.1.min(e.b.1) {
                continue;
            }
            if crosses(e.a, e.b, f.a, f.b) {
                let ((r1, k1), (r2, k2)) =
                    if (e.ring, e.k) <= (f.ring, f.k) { ((e.ring, e.k), (f.ring, f.k)) } else { ((f.ring, f.k), (e.ring, e.k)) };
                return Some((r1, k1, r2, k2));
            }
        }
    }
    None
}

/// Whether segments `a`–`b` and `c`–`d` cross or touch.
fn crosses(a: P2, b: P2, c: P2, d: P2) -> bool {
    let side = |p: P2, q: P2, r: P2| (q - p).cross(r - p);
    let (d1, d2, d3, d4) = (side(c, d, a), side(c, d, b), side(a, b, c), side(a, b, d));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0)) {
        return true;
    }
    let on = |p: P2, q: P2, r: P2| geom::dist_to_segment(r, p, q) < 1e-9;
    on(c, d, a) || on(c, d, b) || on(a, b, c) || on(a, b, d)
}

fn one_line(t: &str, max: usize) -> bool {
    t.chars().count() <= max && !t.chars().any(char::is_control)
}

/// What's wrong with survey area `a`, `who` as messages name it, if anything ([`Model::check`]). Its host's being there
/// is the references' check; that it has a face of this kind is this one's. Where its outline lies on the face is not:
/// off the face, it is in conflict, never refused.
pub fn check(m: &Model, who: &str, a: &SurveyArea) -> Result<(), String> {
    if let Some(host) = m.elements.get(a.host) {
        let category = host.category();
        if !FaceId::HOSTS.contains(&category) {
            return Err(format!("{who}: a {category} has no faces to survey; its host is a wall, a floor, a ceiling, a roof or a column"));
        }
        if !a.face.of(category) {
            return Err(format!("{who}: a {category} has no {} face", a.face.name()));
        }
    }
    if let Some(source) = a.source_linework
        && (source.pending().is_some() || m.elements.get(source).is_some_and(|e| !matches!(e, crate::model::Element::FaceLinework(_))))
    {
        return Err(format!("{who}: the source drawing must be a face linework GUID"));
    }
    if let SurveyKind::Crack(c) = &a.kind {
        let path = &a.outline;
        if !(2..=MAX_POINTS).contains(&path.len())
            || path.first() == path.last()
            || path.windows(2).any(|w| w[0] == w[1])
            || path.iter().any(|q| !q.is_finite() || q.0.abs() > MAX_COORD || q.1.abs() > MAX_COORD)
            || !a.holes.is_empty()
            || a.depth.is_some()
        {
            return Err(format!("{who}: a crack needs an open path with distinct consecutive points, no holes or area depth"));
        }
        if c.width_mm.is_some_and(|x| !x.is_finite() || x <= 0.0 || x > MAX_COORD) {
            return Err(format!("{who}: crack width must be positive in mm"));
        }
        if c.observed_on.as_deref().is_some_and(|d| !is_date(d)) {
            return Err(format!("{who}: observed_on must be a date in YYYY-MM-DD"));
        }
        if [c.direction.as_ref(), c.evolution.as_ref()].into_iter().flatten().any(|t| t.trim().is_empty() || !one_line(t, MAX_TEXT)) {
            return Err(format!("{who}: crack direction and evolution must be nonempty single lines"));
        }
    } else {
        check_ring(who, "outline", &a.outline)?;
    }
    if a.holes.len() > MAX_POINTS {
        return Err(format!("{who}: up to {MAX_POINTS} holes"));
    }
    if a.outline.len() + a.holes.iter().map(Vec::len).sum::<usize>() > MAX_POINTS {
        return Err(format!("{who}: its outline and holes have up to {MAX_POINTS} points in all"));
    }
    for (i, h) in a.holes.iter().enumerate() {
        check_ring(who, &format!("hole {i}"), h)?;
        if !h.first().is_some_and(|q| geom::contains(&a.outline, *q)) {
            return Err(format!("{who}: its hole {i} isn't inside its outline"));
        }
        if let Some(j) = (0..i).find(|j| {
            a.holes
                .get(*j)
                .is_some_and(|o| h.first().is_some_and(|q| geom::contains(o, *q)) || o.first().is_some_and(|q| geom::contains(h, *q)))
        }) {
            return Err(format!("{who}: its holes {j} and {i} overlap; make them one"));
        }
    }
    // No edge of a hole meets the outline's or another hole's.
    let rings: Vec<&[P2]> = std::iter::once(a.outline.as_slice()).chain(a.holes.iter().map(Vec::as_slice)).collect();
    if !a.holes.is_empty()
        && let Some((r1, _, r2, _)) = first_crossing(&rings)
    {
        return Err(if r1 == 0 {
            format!("{who}: its hole {} isn't inside its outline (an edge of it crosses the outline)", r2 - 1)
        } else {
            format!("{who}: its holes {} and {} overlap; make them one", r1 - 1, r2 - 1)
        });
    }
    if let SurveyKind::Item(c) = &a.kind
        && (c.trim().is_empty() || !one_line(c, MAX_TEXT))
    {
        return Err(format!("{who}: a drawn item's category is one line of 1 to {MAX_TEXT} characters (stone, brick, painting…)"));
    }
    if let Some(Decay::Custom(t)) = &a.condition
        && (t.trim().is_empty() || !one_line(t, MAX_TEXT))
    {
        return Err(format!("{who}: a condition of the project's own is one line of 1 to {MAX_TEXT} characters"));
    }
    if let Some(n) = a.severity
        && !SEVERITY.contains(&n)
    {
        return Err(format!("{who}: its severity is 1 (slight) to 5 (the worst), not {n}"));
    }
    for (what, t) in [("description", &a.description), ("intervention", &a.intervention)] {
        if t.chars().count() > MAX_NOTE || t.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
            return Err(format!("{who}: its {what} is text of up to {MAX_NOTE} characters"));
        }
    }
    if let Some(d) = a.depth
        && !(d.is_finite() && d > 0.0 && d <= MAX_COORD)
    {
        return Err(format!("{who}: its depth is a length over 0 mm, or none"));
    }
    if let Some(s) = &a.survey
        && !m.surveys.contains_key(s)
    {
        return Err(format!("{who}: it names survey `{s}`, which the project hasn't; add it with `survey`"));
    }
    if a.photos.len() > MAX_PHOTOS {
        return Err(format!("{who}: up to {MAX_PHOTOS} photos"));
    }
    for p in &a.photos {
        if !photo_path(p) {
            return Err(format!(
                "{who}: photo `{p}` is the path of a file beside the project, relative to its folder (`photos/north-01.jpg`), with no `..`"
            ));
        }
    }
    Ok(())
}

/// Whether `p` is a path relative to a project's folder that stays inside it: no root, no drive, no `..`.
pub fn photo_path(p: &str) -> bool {
    !p.trim().is_empty()
        && one_line(p, MAX_TEXT)
        && !p.starts_with(['/', '\\'])
        && !p.contains(':')
        && p.split(['/', '\\']).all(|part| part != ".." && !part.is_empty())
}

/// What an element's listing says of area `a` beside its own fields: what it measures where its host stands now (mm²,
/// mm, mm³), the share openings take, and its conflict, if any; and, as schedules read them, the same in m² and m³ to the
/// mm² and the mm³ (so a schedule's sums and its CSV come out as written), its host's type and its words.
pub fn quantities_json(m: &Model, a: &SurveyArea, chart: Option<&Chart>) -> Vec<(String, serde_json::Value)> {
    use serde_json::json;
    let r = m.survey_measured_on(a, chart);
    let fine = |x: f64| (x * 1e6).round() / 1e6 + 0.0;
    let host_type = match m.elements.get(a.host) {
        Some(crate::model::Element::Wall(w)) => Some(w.type_name.as_str()),
        Some(crate::model::Element::Floor(f)) => Some(f.type_name.as_str()),
        Some(crate::model::Element::Ceiling(c)) => Some(c.type_name.as_str()),
        Some(crate::model::Element::Roof(r)) => Some(r.type_name.as_str()),
        Some(e) => e.column().map(|c| c.type_name.as_str()),
        None => None,
    };
    let mut out = vec![
        ("area".to_string(), json!(r.area)),
        ("cut".to_string(), json!(r.cut)),
        ("net_area".to_string(), json!(r.net)),
        ("cut_share".to_string(), json!(r.cut_share)),
        ("perimeter".to_string(), json!(fine(r.perimeter))),
        ("outside".to_string(), json!(r.outside)),
        ("conflict".to_string(), json!(r.conflict)),
        ("level".to_string(), json!(m.elements.get(a.host).and_then(|h| m.level_of(h)))),
        // As schedules read them: m², m³ and words.
        ("area_m2".to_string(), json!(fine(r.net / 1e6))),
        ("gross_m2".to_string(), json!(fine(r.area / 1e6))),
        ("cut_m2".to_string(), json!(fine(r.cut / 1e6))),
        ("host_type".to_string(), json!(host_type)),
        ("kind_name".to_string(), json!(a.kind.label())),
        ("condition_name".to_string(), json!(a.condition.as_ref().map(Decay::label))),
        ("face_name".to_string(), json!(a.face.name())),
    ];
    if let SurveyKind::Crack(crack) = &a.kind {
        let length = chart.map(|face| face.path_length(&a.outline));
        out.push(("crack_length_mm".into(), json!(length)));
        out.push(("crack_width_mm".into(), json!(crack.width_mm)));
        out.push(("crack_direction".into(), json!(crack.direction)));
        out.push(("crack_evolution".into(), json!(crack.evolution)));
        out.push(("observed_on".into(), json!(crack.observed_on)));
        out.push(("kind".into(), json!(a.kind)));
        out.push(("survey".into(), json!(a.survey)));
        out.push(("length_m".into(), json!(length.map(|mm| fine(mm / 1000.0)))));
    }
    if let Some(v) = r.volume {
        out.push(("volume".to_string(), json!(v)));
        // The net area as the schedule has it, by the depth: the column's volume is what its area column says, that deep.
        let m3 = fine(r.net / 1e6) * a.depth.unwrap_or(0.0) / 1e3;
        out.push(("volume_m3".to_string(), json!((m3 * 1e9).round() / 1e9 + 0.0)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Session;
    use crate::model::Element;
    use serde_json::json;

    #[test]
    fn scalar_survey_results_equal_the_results_with_lifted_rings() {
        let mut s = Session::new();
        let wall = s.execute("wall", &json!({"points":[[0,0],[4000,0]],"arc":90,"height":3000})).unwrap()["ids"][0].clone();
        let area = s
            .execute(
                "survey_area",
                &json!({
                    "host": wall, "face": "exterior", "depth": 75,
                    "outline": [[-100,500],[2800,500],[2800,2000],[-100,2000]],
                    "holes": [[[1000,800],[1600,800],[1600,1400],[1000,1400]]],
                }),
            )
            .unwrap();
        let id = area["id"].as_u64().unwrap();
        let Some(Element::SurveyArea(area)) = s.model.elements.get(id) else { panic!("missing survey area") };
        let chart = s.model.face_chart(area.host, area.face).unwrap();
        let lifted = s.model.survey_resolved_on(area, Some(&chart));
        assert!(lifted.outline.len() > area.outline.len());
        assert!(lifted.holes[0].len() > area.holes[0].len());
        assert!(lifted.volume.is_some() && lifted.conflict.is_some());
        assert_eq!(s.model.survey_measured_on(area, Some(&chart)), Resolved { outline: Vec::new(), holes: Vec::new(), ..lifted });
    }
}
