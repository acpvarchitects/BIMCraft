//! GeoJSON, read by RFC 7946 and, for the `crs` member older files have, by the GeoJSON 2008 specification it replaced: a
//! collection of features, one feature or a bare geometry. Positions are read as x then y, east then north, also in the
//! systems EPSG lists north first.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::{Dataset, Feature, FileCrs, Geometry, MAX_FEATURES, MAX_FIELDS, MAX_NAME, MAX_NESTED, MAX_POINTS, Point, clean};
use crate::dxf::MAX_FILE_COORD;
use crate::memory::Budget;

/// The features `text` holds, each with the value of its property `layer_by` when one is asked for; or what's wrong with it.
pub fn read(text: &str, layer_by: Option<&str>, budget: &Budget) -> Result<Dataset, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let doc = crate::memory::json(text, budget).map_err(|e| format!("it isn't JSON this reads: {e}"))?;
    let Value::Object(top) = &doc else {
        return Err("it isn't GeoJSON: that is an object with a `type`".into());
    };
    let mut r = Reader { layer_by, found: false, points: 0, fields: BTreeSet::new(), left_out: BTreeMap::new(), said: None };
    let mut features = Vec::new();
    match kind(top) {
        Some("FeatureCollection") => {
            let Some(Value::Array(list)) = top.get("features") else {
                return Err("its `features` isn't a list".into());
            };
            if list.len() > MAX_FEATURES {
                return Err(format!("it holds more than {MAX_FEATURES} features; clip it to the site in a GIS program first"));
            }
            for (i, f) in list.iter().enumerate() {
                budget.check()?;
                features.push(r.feature(f).map_err(|e| format!("feature {}: {e}", i + 1))?);
            }
        }
        Some("Feature") => features.push(r.feature(&doc)?),
        Some(_) => {
            let mut parts = Vec::new();
            r.geometry(&doc, 0, &mut parts)?;
            features.push(Feature { layer: None, parts });
        }
        None => return Err("it isn't GeoJSON: it has no `type`".into()),
    }
    if let Some(by) = layer_by.filter(|_| !r.found) {
        let names: Vec<&str> = r.fields.iter().take(40).map(String::as_str).collect();
        let more = if r.fields.len() > names.len() { "…" } else { "" };
        let there = if names.is_empty() { "none".into() } else { names.join(", ") };
        return Err(format!("no feature has a property `{by}`; they have: {there}{more}"));
    }
    let mut data = Dataset { features, crs: FileCrs::Standard, fields: r.fields, left_out: r.left_out };
    data.crs = match top.get("crs") {
        Some(v) if r.said.is_none_or(|inside| inside == named(v)) => named(v),
        // One part says another system than the file, or than another part.
        Some(_) => FileCrs::Unknown,
        None if r.said.is_some() => r.said.unwrap_or(FileCrs::Unknown),
        None if data.degrees() => FileCrs::Standard,
        None => FileCrs::Unknown,
    };
    Ok(data)
}

fn kind(o: &Map<String, Value>) -> Option<&str> {
    o.get("type").and_then(Value::as_str)
}

/// The system a `crs` member names: `EPSG:n`, `urn:ogc:def:crs:EPSG::n` with or without a version,
/// `http://www.opengis.net/def/crs/EPSG/0/n`, or OGC's CRS84.
fn named(v: &Value) -> FileCrs {
    let Some(name) = v.get("properties").and_then(|p| p.get("name")).and_then(Value::as_str) else { return FileCrs::Unknown };
    let name = name.trim();
    // A pair of systems, plan and height, is one this doesn't read.
    if name.contains([',', '+']) {
        return FileCrs::Unknown;
    }
    let parts: Vec<&str> = name.split([':', '/']).collect();
    match parts.last() {
        Some(last) if last.eq_ignore_ascii_case("CRS84") => FileCrs::Standard,
        Some(last) if parts.iter().any(|p| p.eq_ignore_ascii_case("EPSG")) => last.parse().map_or(FileCrs::Unknown, FileCrs::Named),
        _ => FileCrs::Unknown,
    }
}

struct Reader<'a> {
    layer_by: Option<&'a str>,
    /// Whether a feature has the property the layers are named by.
    found: bool,
    points: usize,
    fields: BTreeSet<String>,
    left_out: BTreeMap<String, usize>,
    /// The system the `crs` members of the features and their geometries name, `Unknown` when they differ.
    said: Option<FileCrs>,
}

impl Reader<'_> {
    fn left(&mut self, what: &str) {
        *self.left_out.entry(what.into()).or_default() += 1;
    }

    /// Takes note of the system a feature or a geometry says it is in, as the 2008 specification lets it.
    fn system(&mut self, o: &Map<String, Value>) {
        let Some(says) = o.get("crs").filter(|v| !v.is_null()).map(named) else { return };
        self.said = Some(self.said.filter(|was| *was != says).map_or(says, |_| FileCrs::Unknown));
    }

    fn feature(&mut self, v: &Value) -> Result<Feature, String> {
        let Value::Object(o) = v else { return Err("it isn't an object".into()) };
        if kind(o) != Some("Feature") {
            return Err("it isn't a GeoJSON `Feature`".into());
        }
        self.system(o);
        let mut layer = None;
        match o.get("properties") {
            None | Some(Value::Null) => {}
            Some(Value::Object(properties)) => {
                for name in properties.keys() {
                    if self.fields.len() < MAX_FIELDS {
                        self.fields.insert(clean(name, MAX_NAME));
                    }
                }
                if let Some(value) = self.layer_by.and_then(|by| properties.get(by)) {
                    self.found = true;
                    let text = match value {
                        Value::Null => String::new(),
                        Value::String(s) => clean(s, MAX_NAME),
                        v => clean(&v.to_string(), MAX_NAME),
                    };
                    layer = Some(text).filter(|t| !t.is_empty());
                }
            }
            Some(_) => return Err("its `properties` isn't an object".into()),
        }
        let mut parts = Vec::new();
        match o.get("geometry") {
            None | Some(Value::Null) => self.left("a feature with no geometry"),
            Some(g) => self.geometry(g, 0, &mut parts)?,
        }
        Ok(Feature { layer, parts })
    }

    /// The parts geometry `v`, inside `depth` collections, draws.
    fn geometry(&mut self, v: &Value, depth: usize, out: &mut Vec<Geometry>) -> Result<(), String> {
        let Value::Object(o) = v else { return Err("its geometry isn't an object".into()) };
        let what = kind(o).ok_or("its geometry has no `type`")?;
        self.system(o);
        if what == "GeometryCollection" {
            if depth >= MAX_NESTED {
                return Err(format!("its geometry collections are nested more than {MAX_NESTED} deep"));
            }
            for g in list(o.get("geometries"), "geometries")? {
                match g {
                    Value::Null => self.left("a feature with no geometry"),
                    g => self.geometry(g, depth + 1, out)?,
                }
            }
            return Ok(());
        }
        let at = o.get("coordinates");
        let part = match what {
            "Point" if list(at, "coordinates")?.is_empty() => Geometry::Points(Vec::new()),
            "Point" => Geometry::Points(vec![self.position(at.unwrap_or(&Value::Null))?]),
            "MultiPoint" => Geometry::Points(self.positions(at)?),
            "LineString" => Geometry::Lines(self.line(at)?.into_iter().collect()),
            "MultiLineString" => {
                let mut lines = Vec::new();
                for l in list(at, "coordinates")? {
                    lines.extend(self.line(Some(l))?);
                }
                Geometry::Lines(lines)
            }
            "Polygon" => Geometry::Polygons(vec![self.rings(at)?]),
            "MultiPolygon" => {
                let mut polygons = Vec::new();
                for p in list(at, "coordinates")? {
                    polygons.push(self.rings(Some(p))?);
                }
                Geometry::Polygons(polygons)
            }
            other => return Err(format!("`{}` isn't a GeoJSON geometry", clean(other, 40))),
        };
        // An empty list of coordinates is a geometry of nothing, by the standard.
        if at.and_then(Value::as_array).is_some_and(Vec::is_empty) {
            self.left("a feature with no geometry");
        }
        if part.points().next().is_some() {
            out.push(part);
        }
        Ok(())
    }

    fn position(&mut self, v: &Value) -> Result<Point, String> {
        self.points += 1;
        if self.points > MAX_POINTS {
            return Err(format!("it holds more than {MAX_POINTS} points; clip it to the site in a GIS program first"));
        }
        let a = v.as_array().filter(|a| a.len() >= 2).ok_or("a position isn't a list of two numbers or three")?;
        let number = |v: &Value| match v.as_f64() {
            Some(x) if x.abs() <= MAX_FILE_COORD => Ok(x),
            Some(_) => Err("a position is past what a drawing holds".to_string()),
            None => Err("a position isn't a list of two numbers or three".to_string()),
        };
        let mut at = a.iter().map(number);
        let (Some(x), Some(y)) = (at.next(), at.next()) else { return Err("a position isn't a list of two numbers or three".into()) };
        Ok(Point { x: x?, y: y?, z: at.next().transpose()? })
    }

    fn positions(&mut self, v: Option<&Value>) -> Result<Vec<Point>, String> {
        list(v, "coordinates")?.iter().map(|p| self.position(p)).collect()
    }

    /// A line's points: none when they are all in one place, which draws nothing.
    fn line(&mut self, v: Option<&Value>) -> Result<Option<Vec<Point>>, String> {
        let mut pts = self.positions(v)?;
        if !pts.first().is_some_and(|a| pts.iter().any(|b| !same(a, b))) {
            if !pts.is_empty() {
                self.left("a line of one point");
            }
            return Ok(None);
        }
        self.level(&mut pts);
        Ok(Some(pts))
    }

    /// A polygon's rings, its outline and its holes, each without the point that closes it.
    fn rings(&mut self, v: Option<&Value>) -> Result<Vec<Vec<Point>>, String> {
        let mut rings = Vec::new();
        for ring in list(v, "coordinates")? {
            let mut pts = self.positions(Some(ring))?;
            let closed = pts.len() > 1 && pts.first().zip(pts.last()).is_some_and(|(a, b)| same(a, b));
            if closed {
                pts.pop();
            }
            let Some(a) = pts.first() else {
                self.left("a ring of fewer than 3 different points");
                continue;
            };
            let second = pts.iter().find(|p| !same(a, p));
            if !second.is_some_and(|b| pts.iter().any(|p| !same(a, p) && !same(b, p))) {
                self.left("a ring of fewer than 3 different points");
                continue;
            }
            if !closed {
                self.left("the end of a ring left open (drawn closed)");
            }
            self.level(&mut pts);
            rings.push(pts);
        }
        Ok(rings)
    }

    /// Takes the heights off a line that has them at some of its points only.
    fn level(&mut self, pts: &mut [Point]) {
        let with = pts.iter().filter(|p| p.z.is_some()).count();
        if with > 0 && with < pts.len() {
            pts.iter_mut().for_each(|p| p.z = None);
            self.left("the heights of a line with some missing (drawn without)");
        }
    }
}

/// Whether two points are one in plan.
fn same(a: &Point, b: &Point) -> bool {
    a.x == b.x && a.y == b.y
}

/// The list `v` is.
fn list<'v>(v: Option<&'v Value>, what: &str) -> Result<&'v [Value], String> {
    v.and_then(Value::as_array).map(Vec::as_slice).ok_or_else(|| format!("its `{what}` isn't a list"))
}
