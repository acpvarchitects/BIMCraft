//! Map layers brought in as drawings ([the area](../../../docs/areas/gis.md)): a map file ([`geojson`], [`shapefile`]) is read into features,
//! put on the project's map system by one rule ([`route`]), and written as a DXF in metres ([`drawing`]), so the project
//! holds, places, hides, snaps to and prints it as any CAD drawing. The drawing's first line is its [`Header`]: which file
//! it came from, the system that was in and the one it was made for. All pure: the files are read by `import_cad`.
//! [`check`] holds a project's setup and its maps against rules given; [`world_file`] says where a picture lies.

pub mod check;
pub mod dbf;
pub mod drawing;
pub mod geojson;
pub mod geotiff;
pub mod grid;
pub mod prj;
pub mod shapefile;
pub mod world_file;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::coordinates::P3;
use crate::crs;
use crate::model::{Georeference, MAX_COORD, MAX_TEXT};

/// What a map file may be, bytes, a Shapefile's table with it.
pub const MAX_FILE: u64 = 32 << 20;
/// The most features a map file may hold.
pub const MAX_FEATURES: usize = 50_000;
/// The most points its features may hold among them.
pub const MAX_POINTS: usize = 500_000;
/// The most points it may mark with a circle: a circle is 64 points each time a plan is drawn.
pub const MAX_MARKS: usize = 20_000;
/// The most layers a map is split into, `_other` and `_none` among them.
pub const MAX_LAYERS: usize = 64;
/// The most property names a reply lists.
pub const MAX_FIELDS: usize = 256;
/// How deep a collection of geometries may be inside a collection.
pub const MAX_NESTED: usize = 8;
/// The most characters of a layer's name, and of a property's in a reply.
pub const MAX_NAME: usize = 128;
/// The largest mark a point is drawn with, mm across, and the one it gets unless told.
pub const MAX_MARK: f64 = 1e6;
pub const MARK: f64 = 1000.0;
/// The layer of the values past the most frequent, and of the features without the property.
const OTHER: &str = "_other";
const NONE: &str = "_none";
/// WGS 84, longitude and latitude: what a GeoJSON that names no system is in.
pub const WGS84: u32 = 4326;
/// What the drawing's first line begins with, its version in it.
const MARKER: &str = "BIMCRAFT-GIS 1 ";
/// What a reply says of a map file's heights: nobody checked what they are measured from.
pub const HEIGHTS: &str = "as in the file; reference unverified";

/// A position as its file gives it: x is east or longitude, y north or latitude, whatever order EPSG lists them in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub z: Option<f64>,
}

/// What a feature draws. A ring is held without the repeated point that closes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Geometry {
    Points(Vec<Point>),
    Lines(Vec<Vec<Point>>),
    Polygons(Vec<Vec<Vec<Point>>>),
}

impl Geometry {
    /// Each of its points.
    pub fn points(&self) -> Box<dyn Iterator<Item = &Point> + '_> {
        match self {
            Geometry::Points(p) => Box::new(p.iter()),
            Geometry::Lines(l) => Box::new(l.iter().flatten()),
            Geometry::Polygons(p) => Box::new(p.iter().flatten().flatten()),
        }
    }
}

/// A feature: the value its layer is named by, if it has one, and its geometry, a collection's flattened into its parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Feature {
    pub layer: Option<String>,
    pub parts: Vec<Geometry>,
}

/// The map system a file is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileCrs {
    /// Longitude and latitude in WGS 84, as RFC 7946 has it.
    Standard,
    /// The EPSG code it names.
    Named(u32),
    /// It names none, or one that can't be read, and its numbers don't say.
    Unknown,
}

/// What a map file holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Dataset {
    pub features: Vec<Feature>,
    pub crs: FileCrs,
    /// The names of its features' properties, up to [`MAX_FIELDS`].
    pub fields: BTreeSet<String>,
    /// What isn't drawn, counted by kind.
    pub left_out: BTreeMap<String, usize>,
    /// What the reader says of it, for the reply: how its text was read, what beside it is missing.
    pub notes: Vec<String>,
    /// Why the system it gives can't be told, when its [`FileCrs`] is unknown: none when it gives none.
    pub unnamed: Option<String>,
}

impl Dataset {
    pub fn points(&self) -> impl Iterator<Item = &Point> {
        self.features.iter().flat_map(|f| &f.parts).flat_map(Geometry::points)
    }

    /// Whether anything in it has a height.
    pub fn heights(&self) -> bool {
        self.points().any(|p| p.z.is_some())
    }

    /// The middle of the box round it, in its own numbers.
    pub fn middle(&self) -> Option<(f64, f64)> {
        let mut points = self.points();
        let first = points.next()?;
        let b = points.fold([first.x, first.y, first.x, first.y], |b, p| [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)]);
        Some(((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0))
    }

    /// Whether every position could be a longitude and a latitude.
    pub fn degrees(&self) -> bool {
        self.points().all(|p| p.x.abs() <= 180.0 && p.y.abs() <= 90.0)
    }
}

/// How a file's numbers get to the project's map system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// They are in it: untouched.
    Same,
    /// They are on the same grid of another frame: untouched, and the frames may differ by a little that isn't corrected.
    SameGrid,
    /// They are longitude and latitude, projected to its grid.
    Project,
}

/// `EPSG:n (name)`.
pub fn spelled(code: u32) -> String {
    match crs::name(code) {
        Some(name) => format!("EPSG:{code} ({name})"),
        None => format!("EPSG:{code}"),
    }
}

/// How numbers in system `file` get to the project's, `site`; or why they don't.
pub fn route(file: u32, site: u32) -> Result<Route, String> {
    if file == site {
        return Ok(Route::Same);
    }
    if !crs::known(file) {
        return Err(format!("EPSG:{file} isn't a CRS this version knows"));
    }
    if crs::geographic(file) == Some(true) {
        return Ok(Route::Project);
    }
    if crs::same_grid(file, site) {
        return Ok(Route::SameGrid);
    }
    Err(format!(
        "it is in {} and the project in {}: BIMCraft doesn't convert between them. Convert the file to EPSG:{site} in a GIS program, or \
         give `crs` if the file says it wrong",
        spelled(file),
        spelled(site)
    ))
}

/// What a reply says of numbers in system `file` used as they are in `site`, its grid by another name.
pub fn one_grid(file: u32, site: u32) -> String {
    format!(
        "the file is in {} and the project in {}: one grid on two frames, which may differ by decimetres or more; its numbers are \
         used as they are, and nothing was corrected",
        spelled(file),
        spelled(site)
    )
}

/// What a reply says of a file that says it is in system `says` read in `given`, the `crs` parameter.
pub fn read_as_given(says: u32, given: u32) -> String {
    format!("the file is in {} by what it says; read in {}, the `crs` given", spelled(says), spelled(given))
}

/// What a reply says of a file whose system can't be told, for the reason `why`, read in `given`, the `crs` parameter.
pub fn told_by_crs(why: &str, given: u32) -> String {
    format!("{why}; read in {}, the `crs` given", spelled(given))
}

/// Map system `code` as a reply gives it.
pub fn system(code: u32) -> Value {
    json!({"code": code, "name": crs::name(code)})
}

/// The system `v`, a `crs` parameter, names: `EPSG:7792`, or its number.
pub fn crs_param(v: &Value) -> Option<u32> {
    match v {
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        Value::String(s) => crs::code(s),
        _ => None,
    }
}

/// `text` as one line a drawing can hold: control characters are spaces and a backslash a slash, so no line break, `\U+` or
/// formatting code is left in it; trimmed, and cut to `max` characters.
pub fn clean(text: &str, max: usize) -> String {
    let line: String = text
        .trim()
        .chars()
        .take(max)
        .map(|c| match c {
            '\\' => '/',
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => ' ',
            c => c,
        })
        .collect();
    line.trim().to_string()
}

/// Whether `path` is a map file's, by its extension.
pub fn is_map(path: &std::path::Path) -> bool {
    has_ext(path, "geojson") || has_ext(path, "json") || is_shapefile(path)
}

/// Whether `path` is a Shapefile's .shp, by its extension.
pub fn is_shapefile(path: &std::path::Path) -> bool {
    has_ext(path, "shp")
}

fn has_ext(path: &std::path::Path, ext: &str) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

// ---------- what the readers share ----------

/// Counts one more `what` that isn't drawn.
pub(crate) fn count(left_out: &mut BTreeMap<String, usize>, what: &str) {
    *left_out.entry(what.into()).or_default() += 1;
}

/// The error of a `layer_by` no feature has, with the names there are.
fn no_property(by: &str, fields: &BTreeSet<String>) -> String {
    let names: Vec<&str> = fields.iter().take(40).map(String::as_str).collect();
    let more = if fields.len() > names.len() { "…" } else { "" };
    let there = if names.is_empty() { "none".into() } else { names.join(", ") };
    format!("no feature has a property `{by}`; they have: {there}{more}")
}

/// A line of points `pts`: none when they are all in one place, which draws nothing.
pub(crate) fn line(mut pts: Vec<Point>, left_out: &mut BTreeMap<String, usize>) -> Option<Vec<Point>> {
    if !pts.first().is_some_and(|a| pts.iter().any(|b| !same(a, b))) {
        if !pts.is_empty() {
            count(left_out, "a line of one point");
        }
        return None;
    }
    level(&mut pts, left_out);
    Some(pts)
}

/// A polygon's ring, its outline or a hole, of points `pts`, without the one that closes it.
pub(crate) fn ring(mut pts: Vec<Point>, left_out: &mut BTreeMap<String, usize>) -> Option<Vec<Point>> {
    let closed = pts.len() > 1 && pts.first().zip(pts.last()).is_some_and(|(a, b)| same(a, b));
    if closed {
        pts.pop();
    }
    let second = pts.first().and_then(|a| pts.iter().find(|p| !same(a, p)).map(|b| (a, b)));
    if !second.is_some_and(|(a, b)| pts.iter().any(|p| !same(a, p) && !same(b, p))) {
        count(left_out, "a ring of fewer than 3 different points");
        return None;
    }
    if !closed {
        count(left_out, "the end of a ring left open (drawn closed)");
    }
    level(&mut pts, left_out);
    Some(pts)
}

/// Takes the heights off a line that has them at some of its points only.
fn level(pts: &mut [Point], left_out: &mut BTreeMap<String, usize>) {
    let with = pts.iter().filter(|p| p.z.is_some()).count();
    if with > 0 && with < pts.len() {
        pts.iter_mut().for_each(|p| p.z = None);
        count(left_out, "the heights of a line with some missing (drawn without)");
    }
}

/// Whether two points are one in plan.
fn same(a: &Point, b: &Point) -> bool {
    a.x == b.x && a.y == b.y
}

/// The layers a dataset is drawn on.
#[derive(Clone, Debug, PartialEq)]
pub struct Layers {
    /// Their names, in order: `_other` and `_none` last.
    pub names: Vec<String>,
    /// Each feature's, by place in `names`.
    pub of: Vec<usize>,
    /// How many values went to `_other`.
    pub other: usize,
    /// Each layer's colour, a standard index: one without takes the next of the drawing's own list.
    pub colors: Vec<u8>,
}

impl Layers {
    /// One layer named `name`.
    pub fn one(data: &Dataset, name: &str) -> Layers {
        let name = clean(name, MAX_NAME);
        Layers {
            names: vec![if name.is_empty() { "Map".into() } else { name }],
            of: vec![0; data.features.len()],
            other: 0,
            colors: Vec::new(),
        }
    }

    /// One for each of the most frequent values (ties by name), one for the rest and one for the features without a value.
    pub fn by_value(data: &Dataset) -> Layers {
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for v in data.features.iter().filter_map(|f| f.layer.as_deref()) {
            *count.entry(v).or_default() += 1;
        }
        let mut values: Vec<(&str, usize)> = count.into_iter().collect();
        values.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let other = values.len().saturating_sub(MAX_LAYERS - 2);
        values.truncate(MAX_LAYERS - 2);
        let mut names: Vec<String> = values.iter().map(|(v, _)| (*v).to_string()).collect();
        names.sort();
        if other > 0 && !names.iter().any(|n| n == OTHER) {
            names.push(OTHER.into());
        }
        if data.features.iter().any(|f| f.layer.is_none()) && !names.iter().any(|n| n == NONE) {
            names.push(NONE.into());
        }
        let place: BTreeMap<&str, usize> = names.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
        let of = data
            .features
            .iter()
            .map(|f| match &f.layer {
                Some(v) => place.get(v.as_str()).or_else(|| place.get(OTHER)),
                None => place.get(NONE),
            })
            .map(|i| i.copied().unwrap_or(0))
            .collect();
        Layers { names, of, other, colors: Vec::new() }
    }
}

/// Where a map drawing came from: one line of JSON at the head of its DXF, in a comment every reader passes over.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Header {
    /// The version of BIMCraft that wrote it.
    #[serde(default)]
    pub version: String,
    /// The map file's name.
    #[serde(default)]
    pub file: String,
    /// The EPSG code its numbers were in, and that of the project's system, which the drawing's are in.
    pub source_crs: u32,
    pub target_crs: u32,
    /// Whether the numbers were projected, or are the file's own.
    #[serde(default)]
    pub converted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// For what `import_osm` drew round its buildings, where the project stood on the map then: such a drawing is replaced by
    /// the next import, and stays where it is in the project as long as the project stands there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub osm_site: Option<Stand>,
}

/// Where a project stands on its map system: what of its [`Georeference`] places a drawing in plan.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stand {
    pub eastings: f64,
    pub northings: f64,
    pub rotation: f64,
    pub scale: f64,
}

impl Stand {
    pub fn of(site: &Georeference) -> Stand {
        Stand { eastings: site.eastings, northings: site.northings, rotation: site.rotation, scale: site.scale }
    }

    /// Whether it is where `other` is, to what a file's numbers may lose: a hundredth of a millimetre.
    pub fn is(&self, other: &Stand) -> bool {
        let near = |a: f64, b: f64, by: f64| (a - b).abs() <= by;
        near(self.eastings, other.eastings, 0.01)
            && near(self.northings, other.northings, 0.01)
            && near(self.rotation, other.rotation, 1e-9)
            && near(self.scale, other.scale, 1e-12)
    }
}

impl Header {
    /// The comment it is, as a DXF's first pair.
    pub fn write(&self) -> String {
        format!("999\n{MARKER}{}\n", serde_json::to_string(self).unwrap_or_default())
    }

    /// The header at the head of a drawing's bytes: none for a drawing that isn't a map's, and for one it can't read.
    pub fn read(head: &[u8]) -> Option<Header> {
        let mut lines = head.split(|b| *b == b'\n');
        if lines.next()?.trim_ascii() != b"999" {
            return None;
        }
        let line = std::str::from_utf8(lines.next()?).ok()?;
        let mut header: Header = serde_json::from_str(line.strip_prefix(MARKER)?).ok()?;
        let texts = [&mut header.layer_by, &mut header.source, &mut header.licence, &mut header.date];
        for text in texts.into_iter().flatten().chain([&mut header.file, &mut header.version]) {
            *text = clean(text, MAX_TEXT);
        }
        Some(header)
    }
}

/// What a map brought in, for the reply.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub header: Header,
    /// The EPSG code of the project's map system now.
    pub site: u32,
    pub heights: bool,
    /// How many features the file held, the names of their properties, and what of it isn't drawn: none for a drawing the
    /// project already held.
    pub read: Option<(usize, BTreeSet<String>, BTreeMap<String, usize>)>,
}

impl Report {
    pub fn json(&self) -> Value {
        let h = &self.header;
        let mut out = json!({
            "file_crs": system(h.source_crs),
            "site_crs": system(self.site),
            "converted": h.converted,
            "heights": if self.heights { HEIGHTS } else { "none" },
            "source": h.source, "licence": h.licence, "date": h.date,
        });
        if let Some((features, fields, left_out)) = &self.read {
            out["features"] = json!(features);
            out["fields"] = json!(fields);
            out["left_out"] = json!(left_out);
        }
        out
    }
}

/// Millimetres to each unit of drawing `cad`'s elevations, placed as `import`: the import's scale, but a map's are metres
/// whatever the scale of the grid, which is the plan's alone.
pub fn rise(cad: &crate::cad::Cad, import: &crate::model::CadImport) -> f64 {
    if Header::read(cad.head()).is_some() { 1000.0 } else { import.scale }
}

/// An error when a drawing whose bulk is `corners`, metres on the map, lies past what a model reaches once `site` places it.
pub fn reaches(site: &Georeference, corners: [crate::geom::P2; 2]) -> Result<(), String> {
    let [lo, hi] = corners;
    let far = [(lo.0, lo.1), (hi.0, lo.1), (hi.0, hi.1), (lo.0, hi.1)]
        .into_iter()
        .map(|(x, y)| site.to_internal([x * 1000.0, y * 1000.0, 0.0]))
        .filter(|[x, y, _]: &P3| !(x.abs() <= MAX_COORD && y.abs() <= MAX_COORD))
        .map(|[x, y, _]| x.hypot(y) / 1e6)
        .reduce(f64::max);
    match far {
        None => Ok(()),
        Some(km) => Err(format!(
            "the map lands {km:.0} km from the project's origin, past what a model holds: check where the project is (`location`) \
             and the file's `crs`"
        )),
    }
}
