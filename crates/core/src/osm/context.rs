//! What is round the buildings: the streets, railways, water and green of an OpenStreetMap file as a map's features
//! ([`crate::gis`]), in longitude and latitude, one layer for each [`Class`]. [`TABLE`] says which tags make which class, for
//! what is read here and for what Overpass is asked. Only outlines and centrelines are drawn, so an area cut by the box is the
//! edges of it that are inside, never a ring closed along the box.
//!
//! Data (c) OpenStreetMap contributors, under the Open Database Licence (ODbL).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::{Joined, LonLat, Osm, Tags, join, key};
use crate::gis::{self, Dataset, Feature, FileCrs, Geometry, MAX_FEATURES, MAX_POINTS, Point, count};

/// A kind of thing round a site, and the layer it is drawn on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    Roads,
    Rail,
    Water,
    Green,
}

impl Class {
    /// Every class, in the order one is looked for: what is in two of the classes asked for goes to the first.
    pub const ALL: [Class; 4] = [Class::Roads, Class::Rail, Class::Water, Class::Green];

    /// Its name, as `context` lists it and as its layer is called.
    pub fn name(self) -> &'static str {
        match self {
            Class::Roads => "roads",
            Class::Rail => "rail",
            Class::Water => "water",
            Class::Green => "green",
        }
    }

    /// Its layer's colour, a standard index: dark grey, dark red, blue and green.
    fn color(self) -> u8 {
        match self {
            Class::Roads => 250,
            Class::Rail => 14,
            Class::Water => 154,
            Class::Green => 94,
        }
    }
}

/// Which classes are asked for: none by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Classes([bool; Class::ALL.len()]);

impl Classes {
    pub const ALL: Classes = Classes([true; Class::ALL.len()]);

    pub fn of(classes: &[Class]) -> Classes {
        Classes(Class::ALL.map(|c| classes.contains(&c)))
    }

    pub fn is_empty(self) -> bool {
        !self.0.contains(&true)
    }

    /// Those asked for, in [`Class::ALL`]'s order.
    pub fn iter(self) -> impl Iterator<Item = Class> {
        Class::ALL.into_iter().zip(self.0).filter_map(|(c, on)| on.then_some(c))
    }
}

/// What a tag's features are drawn as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Draws {
    /// The outline of a closed way or a multipolygon.
    Area,
    /// A way's centreline.
    Line,
    /// A way's centreline, or an outline where it is mapped as one: a closed way with `area=yes`, or a multipolygon.
    Either,
}

struct Row {
    class: Class,
    key: &'static str,
    values: &'static [&'static str],
    draws: Draws,
}

/// The tags of each class. An area's rows come before a line's: a closed way that has both is an area.
const TABLE: [Row; 10] = [
    Row {
        class: Class::Roads,
        key: "highway",
        values: &[
            "motorway",
            "motorway_link",
            "trunk",
            "trunk_link",
            "primary",
            "primary_link",
            "secondary",
            "secondary_link",
            "tertiary",
            "tertiary_link",
            "unclassified",
            "residential",
            "living_street",
            "pedestrian",
            "service",
            "road",
            "track",
        ],
        draws: Draws::Either,
    },
    Row {
        class: Class::Rail,
        key: "railway",
        values: &["rail", "light_rail", "narrow_gauge", "subway", "tram", "monorail", "funicular"],
        draws: Draws::Line,
    },
    Row { class: Class::Water, key: "natural", values: &["water"], draws: Draws::Area },
    Row { class: Class::Water, key: "waterway", values: &["riverbank", "dock"], draws: Draws::Area },
    Row { class: Class::Water, key: "landuse", values: &["reservoir", "basin"], draws: Draws::Area },
    Row { class: Class::Water, key: "waterway", values: &["river", "stream", "canal", "drain", "ditch"], draws: Draws::Line },
    Row { class: Class::Water, key: "natural", values: &["coastline"], draws: Draws::Line },
    Row { class: Class::Green, key: "leisure", values: &["park", "garden", "common", "nature_reserve", "golf_course"], draws: Draws::Area },
    Row {
        class: Class::Green,
        key: "landuse",
        values: &["forest", "grass", "meadow", "recreation_ground", "village_green", "cemetery", "allotments"],
        draws: Draws::Area,
    },
    Row { class: Class::Green, key: "natural", values: &["wood", "scrub", "heath", "grassland"], draws: Draws::Area },
];

/// The most points of the file gathered for the outlines of multipolygons, which may name one way many times over: past it
/// the rest are left out. A few times what a map may hold.
const MAX_GATHERED: usize = 5_000_000;

const PAST: &str = "past the most a map holds";
const OUTSIDE: &str = "outside the box";
const UNDERGROUND: &str = "underground (a tunnel or a culvert)";
const MISSING: &str = "a line with a point missing from the file, or not on the Earth";
const TOO_LONG: &str = "a line of too many points";
const FAR: &str = "too far from the project's origin";
const OPEN: &str = "an area whose outline isn't closed in the file";
const OPEN_RING: &str = "a ring of an area that isn't closed in the file (its other rings are drawn)";
const PARTIAL: &str = "a line of an area's outline missing from the file (its whole rings are drawn)";

/// What Overpass is asked for `classes` in the box `at` (`(south,west,north,east)`): nothing for none.
pub(crate) fn query(classes: Classes, at: &str) -> String {
    let rows = classes.iter().flat_map(|c| TABLE.iter().filter(move |r| r.class == c));
    rows.map(|r| {
        let tag = format!("[\"{}\"~\"^({})$\"]", r.key, r.values.join("|"));
        let areas = if r.draws == Draws::Line { String::new() } else { format!("relation{tag}[\"type\"=\"multipolygon\"]{at};") };
        format!("way{tag}{at};{areas}")
    })
    .collect()
}

/// The row of the first of `classes` whose tags these are: of its rows, one that fits a way that is `closed` or isn't.
fn row_of(tags: &Tags, classes: Classes, closed: bool) -> Option<&'static Row> {
    let is = |r: &&Row| tags.get(r.key).is_some_and(|v| r.values.contains(&v.as_str()));
    classes.iter().find_map(|c| {
        let mut rows = TABLE.iter().filter(|r| r.class == c).filter(is);
        let first = rows.next()?;
        let fits = |r: &&'static Row| closed || r.draws != Draws::Area;
        Some(std::iter::once(first).chain(rows).find(fits).unwrap_or(first))
    })
}

/// Whether it runs under the ground, where a plan of the site doesn't show it. A passage through a building is at its street.
fn underground(tags: &Tags) -> bool {
    tags.get("tunnel").is_some_and(|v| !matches!(v.trim(), "" | "no" | "building_passage"))
        || tags.get("location").is_some_and(|v| v.trim() == "underground")
}

fn closed(pts: &[LonLat]) -> bool {
    pts.len() >= 4 && pts.first().map(|p| key(*p)) == pts.last().map(|p| key(*p))
}

/// The part of segment `a`-`b` in the box `[south, west, north, east]`, as shares of its length: none when it misses it.
fn crossing(a: LonLat, b: LonLat, [south, west, north, east]: [f64; 4]) -> Option<(f64, f64)> {
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (at, by, low, high) in [(a.0, b.0 - a.0, west, east), (a.1, b.1 - a.1, south, north)] {
        if by == 0.0 {
            if at < low || at > high {
                return None;
            }
            continue;
        }
        let (s, t) = ((low - at) / by, (high - at) / by);
        from = from.max(s.min(t));
        to = to.min(s.max(t));
    }
    (from <= to).then_some((from, to))
}

/// The pieces of a line that lie in the box, cut where it crosses the box's edge.
fn inside_box(pts: &[LonLat], bbox: [f64; 4]) -> Vec<Vec<LonLat>> {
    let mut pieces: Vec<Vec<LonLat>> = Vec::new();
    let mut piece: Vec<LonLat> = Vec::new();
    // One that only touches the box is a point, and draws nothing.
    let mut end = |piece: &mut Vec<LonLat>| {
        let piece = std::mem::take(piece);
        if piece.iter().any(|p| Some(p) != piece.first()) {
            pieces.push(piece);
        }
    };
    for (a, b) in pts.iter().zip(pts.iter().skip(1)) {
        let Some((from, to)) = crossing(*a, *b, bbox) else {
            end(&mut piece);
            continue;
        };
        let at = |t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        if from > 0.0 || piece.is_empty() {
            end(&mut piece);
            piece.push(if from > 0.0 { at(from) } else { *a });
        }
        piece.push(if to < 1.0 { at(to) } else { *b });
        if to < 1.0 {
            end(&mut piece);
        }
    }
    end(&mut piece);
    pieces
}

/// The features gathered so far, and what was left out.
struct Gather<'a> {
    features: Vec<Feature>,
    points: usize,
    left_out: BTreeMap<String, usize>,
    bbox: Option<[f64; 4]>,
    reaches: &'a dyn Fn(LonLat) -> bool,
}

impl Gather<'_> {
    fn leave(&mut self, what: &str) {
        count(&mut self.left_out, what);
    }

    /// One feature of `class`: `areas` its rings, each closed, or `lines`; cut to the box.
    fn add(&mut self, class: Class, areas: Vec<Vec<LonLat>>, lines: Vec<Vec<LonLat>>) {
        if self.features.len() >= MAX_FEATURES {
            return self.leave(PAST);
        }
        let (mut rings, mut cut) = (Vec::new(), Vec::new());
        for (pts, area) in areas.into_iter().map(|a| (a, true)).chain(lines.into_iter().map(|l| (l, false))) {
            match self.bbox {
                Some(b) if !pts.iter().all(|(x, y)| (b[1]..=b[3]).contains(x) && (b[0]..=b[2]).contains(y)) => {
                    cut.extend(inside_box(&pts, b));
                }
                _ if area => rings.push(pts),
                _ => cut.push(pts),
            }
        }
        if rings.is_empty() && cut.is_empty() {
            return self.leave(OUTSIDE);
        }
        let points = rings.iter().chain(&cut).map(Vec::len).sum::<usize>();
        if self.points + points > MAX_POINTS {
            return self.leave(PAST);
        }
        if !rings.iter().chain(&cut).flatten().all(|p| (self.reaches)(*p)) {
            return self.leave(FAR);
        }
        let pts = |l: Vec<LonLat>| l.into_iter().map(|(x, y)| Point { x, y, z: None }).collect::<Vec<_>>();
        let rings: Vec<Vec<Point>> = rings.into_iter().filter_map(|r| gis::ring(pts(r), &mut self.left_out)).collect();
        let cut: Vec<Vec<Point>> = cut.into_iter().filter_map(|l| gis::line(pts(l), &mut self.left_out)).collect();
        let mut parts = Vec::new();
        if !rings.is_empty() {
            parts.push(Geometry::Polygons(vec![rings]));
        }
        if !cut.is_empty() {
            parts.push(Geometry::Lines(cut));
        }
        if !parts.is_empty() {
            self.points += points;
            self.features.push(Feature { layer: Some(class.name().into()), parts });
        }
    }
}

/// The features of `classes` in `osm`, in longitude and latitude, each layered by its class: cut to `bbox` (south, west,
/// north, east) if there is one, and those with a point that isn't one `reaches` takes left out. The multipolygons first, then
/// the ways, each by id; what is past the caps of a map ([`MAX_FEATURES`], [`MAX_POINTS`]) is counted with the rest left out.
pub fn read(osm: &Osm, classes: Classes, bbox: Option<[f64; 4]>, reaches: &dyn Fn(LonLat) -> bool) -> Dataset {
    let mut all = Gather { features: Vec::new(), points: 0, left_out: BTreeMap::new(), bbox, reaches };
    let mut gathered = 0usize;
    // The ways a multipolygon drew, or counted, by its class: one tagged as its area is isn't drawn or counted again.
    let mut drawn: HashSet<(i64, Class)> = HashSet::new();
    for r in osm.relations.values().filter(|r| r.tags.get("type").is_some_and(|t| t == "multipolygon")) {
        let Some(row) = row_of(&r.tags, classes, true).filter(|r| r.draws != Draws::Line) else { continue };
        if underground(&r.tags) {
            all.leave(UNDERGROUND);
            continue;
        }
        // A way that is only an area can't be drawn alone when it isn't closed: it is told with the outline it is a side of.
        let side = |id: i64| osm.ways.get(&id).and_then(|w| row_of(&w.tags, classes, false)).is_some_and(|r| r.draws == Draws::Area);
        let (mut outer, mut inner, mut missing, mut past) = (Vec::new(), Vec::new(), r.too_many, false);
        let mut ways: HashSet<i64> = HashSet::new();
        for m in r.members.iter().filter(|m| m.kind == "way") {
            if !ways.insert(m.id) {
                continue;
            }
            let way = osm.ways.get(&m.id).filter(|_| m.inline.is_empty());
            gathered += way.map_or(m.inline.len(), |w| w.inline.len().max(w.refs.len()));
            if gathered > MAX_GATHERED {
                past = true;
                break;
            }
            let pts = if m.inline.is_empty() { way.and_then(|w| osm.points(w).ok()) } else { Some(m.inline.clone()) };
            match pts.filter(|p| p.iter().all(|q| q.0.is_finite() && q.1.is_finite())) {
                Some(p) if m.role == "inner" => inner.push((m.id, p)),
                Some(p) => outer.push((m.id, p)),
                None => {
                    missing = true;
                    if way.is_some() && side(m.id) {
                        drawn.insert((m.id, row.class));
                    }
                }
            }
        }
        if past {
            all.leave(PAST);
            continue;
        }
        // A ring that doesn't close is left out, never closed by a line that isn't there.
        let (mut rings, mut left) = (Vec::new(), 0);
        for ways in [outer, inner] {
            let (ids, lines): (Vec<i64>, Vec<Vec<LonLat>>) = ways.into_iter().unzip();
            let sides = ids.iter().zip(&lines).filter(|(id, l)| !closed(l) && side(**id)).map(|(id, _)| (*id, row.class));
            drawn.extend(sides);
            let Joined { rings: made, open, used } = join(lines);
            drawn.extend(used.into_iter().filter_map(|i| ids.get(i)).map(|id| (*id, row.class)));
            rings.extend(made);
            left += open;
        }
        if rings.is_empty() {
            all.leave(OPEN);
            continue;
        }
        if missing || left > 0 {
            all.leave(if missing { PARTIAL } else { OPEN_RING });
        }
        all.add(row.class, rings, Vec::new());
    }
    for (id, w) in &osm.ways {
        // Its class doesn't hang on whether it is closed, so its points are looked at only when it has one.
        let Some(any) = row_of(&w.tags, classes, true) else { continue };
        if drawn.contains(&(*id, any.class)) {
            continue;
        }
        if underground(&w.tags) {
            all.leave(UNDERGROUND);
            continue;
        }
        if w.too_long {
            all.leave(TOO_LONG);
            continue;
        }
        let Some(pts) = osm.points(w).ok().filter(|p| !p.is_empty() && p.iter().all(|q| q.0.is_finite() && q.1.is_finite())) else {
            all.leave(MISSING);
            continue;
        };
        let closed = closed(&pts);
        let Some(row) = row_of(&w.tags, classes, closed) else { continue };
        let area = match row.draws {
            Draws::Area => true,
            Draws::Line => false,
            Draws::Either => closed && w.tags.get("area").is_some_and(|v| v.trim() == "yes"),
        };
        match (area, closed) {
            (true, false) => all.leave(OPEN),
            (true, true) => all.add(row.class, vec![pts], Vec::new()),
            (false, _) => all.add(row.class, Vec::new(), vec![pts]),
        }
    }
    let Gather { features, left_out, .. } = all;
    Dataset { features, crs: FileCrs::Standard, fields: BTreeSet::new(), left_out, notes: Vec::new(), unnamed: None }
}

/// The layers `data`, what [`read`] made, is drawn on: one for each class it has, in [`Class::ALL`]'s order, in the class's colour.
pub fn layers(data: &Dataset) -> gis::Layers {
    let class = |f: &Feature| Class::ALL.into_iter().find(|c| f.layer.as_deref() == Some(c.name()));
    let there: Vec<Class> = {
        let of: HashSet<Class> = data.features.iter().filter_map(class).collect();
        Class::ALL.into_iter().filter(|c| of.contains(c)).collect()
    };
    gis::Layers {
        names: there.iter().map(|c| c.name().to_string()).collect(),
        of: data.features.iter().map(|f| there.iter().position(|c| Some(*c) == class(f)).unwrap_or(0)).collect(),
        other: 0,
        colors: there.iter().map(|c| c.color()).collect(),
    }
}
