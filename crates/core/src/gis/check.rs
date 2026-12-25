//! The check of `coordinates` ([the area](../../../../docs/areas/gis.md#checking-a-project-against-rules)): whether the project's
//! map system, points and true north follow the [`Rules`] given, and what each imported drawing says of the system it is in.
//! It reads the model and changes nothing. The rules are the caller's, an object or a file ([`from_file`]), and never kept; an
//! error about a file says what is wrong and on which line, never what the file holds.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value, json};

use super::{Header, crs_param, one_grid, spelled};
use crate::cad::Cad;
use crate::coordinates::P3;
use crate::crs;
use crate::model::{CadImport, Element, Georeference, Id, MAX_COORD, MAX_MAP, Model, cad_place};

/// The most a file of rules holds, bytes.
pub const MAX_FILE: u64 = 64 << 10;
/// The most map systems the rules allow.
const MAX_CODES: usize = 100;
/// How far a point may stand from where a rule wants it when the rule doesn't say, mm.
const TOLERANCE: f64 = 1.0;
/// What the arithmetic of a turn may leave between two angles that are one, degrees.
const SAME_ANGLE: f64 = 1e-9;
/// What the arithmetic, and a fix written to the thousandth ([`short`]), may leave between two lengths that are one, mm.
const SAME_LENGTH: f64 = 0.001;
const NAMES: [&str; 7] =
    ["crs", "true_north", "base_at_internal_origin", "base_height", "survey_at_shared_zero", "layers_same_crs", "layers_need_source"];

/// The keys the rules have between them.
const KEYS: [&str; 6] = ["severity", "allowed", "angle", "tolerance", "min", "max"];

/// How grave the rules say a finding is: the check warns the same whatever it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    fn name(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }
}

/// What a project is held against: the rules given, each with its severity. Lengths are mm and angles degrees.
#[derive(Clone, Debug, Default, PartialEq)]
struct Rules {
    /// The EPSG codes the active site may be in.
    crs: Option<(Severity, Vec<u32>)>,
    /// The angle from project north to true north, clockwise positive as the report's, and how far from it is well.
    true_north: Option<(Severity, f64, f64)>,
    base_at_internal_origin: Option<(Severity, f64)>,
    /// The least and the most the Project Base Point's shared elevation may be.
    base_height: Option<(Severity, Option<f64>, Option<f64>)>,
    survey_at_shared_zero: Option<(Severity, f64)>,
    layers_same_crs: Option<Severity>,
    layers_need_source: Option<Severity>,
}

/// One rule as it is read: its name, its keys, and the text of the file it is from, if it is from one.
struct Rule<'a> {
    name: &'a str,
    given: &'a Map<String, Value>,
    text: Option<&'a str>,
}

/// Where `key` is first written as a key in `text`.
fn key_at(text: &str, key: &str) -> Option<usize> {
    let quoted = Value::from(key).to_string();
    text.match_indices(&quoted).map(|(i, _)| i).find(|i| text[i + quoted.len()..].trim_start().starts_with(':'))
}

/// How an error names `key`, one there is no rule or part by, in the rule `within` if it is in one: as it is written, or, from a
/// file, by its line alone, unless it is a word of the rules' own.
fn unknown(key: &str, within: Option<&str>, text: Option<&str>) -> String {
    let Some(text) = text.filter(|_| !NAMES.contains(&key) && !KEYS.contains(&key)) else { return format!("`{key}`") };
    let from = within.and_then(|rule| key_at(text, rule)).unwrap_or(0);
    match key_at(&text[from..], key) {
        Some(i) => format!("a key on line {}", text[..from + i].matches('\n').count() + 1),
        None => "one of its keys".into(),
    }
}

/// JSON no object of which has a key twice: [`Value`] would keep the last and say nothing of the first.
struct Once;

impl<'de> Deserialize<'de> for Once {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Once, D::Error> {
        d.deserialize_any(Once)
    }
}

impl<'de> Visitor<'de> for Once {
    type Value = Once;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("JSON")
    }

    fn visit_bool<E>(self, _: bool) -> Result<Once, E> {
        Ok(Once)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Once, E> {
        Ok(Once)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Once, E> {
        Ok(Once)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Once, E> {
        Ok(Once)
    }

    fn visit_str<E>(self, _: &str) -> Result<Once, E> {
        Ok(Once)
    }

    fn visit_unit<E>(self) -> Result<Once, E> {
        Ok(Once)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Once, A::Error> {
        while a.next_element::<Once>()?.is_some() {}
        Ok(Once)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Once, A::Error> {
        let mut keys = BTreeSet::new();
        while let Some(key) = a.next_key::<String>()? {
            if !keys.insert(key) {
                return Err(A::Error::custom("a key given twice"));
            }
            a.next_value::<Once>()?;
        }
        Ok(Once)
    }
}

impl Rule<'_> {
    fn bad(&self, what: impl std::fmt::Display) -> String {
        format!("`{}`: {what}", self.name)
    }

    /// Refuses a key that isn't `severity` or one of `keys`.
    fn only(&self, keys: &[&str]) -> Result<(), String> {
        match self.given.keys().find(|k| *k != "severity" && !keys.contains(&k.as_str())) {
            Some(k) => {
                let takes: Vec<String> = ["severity"].iter().chain(keys).map(|k| format!("`{k}`")).collect();
                Err(self.bad(format!("{} isn't one of its keys: {}", unknown(k, Some(self.name), self.text), takes.join(", "))))
            }
            None => Ok(()),
        }
    }

    fn severity(&self) -> Result<Severity, String> {
        match self.given.get("severity").and_then(Value::as_str) {
            Some("error") => Ok(Severity::Error),
            Some("warning") => Ok(Severity::Warning),
            Some("info") => Ok(Severity::Info),
            _ => Err(self.bad("`severity` says how grave breaking it is: error, warning or info")),
        }
    }

    /// The number under `key`, from `least` to `most`: none when it isn't given.
    fn number(&self, key: &str, unit: &str, least: f64, most: f64) -> Result<Option<f64>, String> {
        let Some(v) = self.given.get(key) else { return Ok(None) };
        match v.as_f64().filter(|x| (least..=most).contains(x)) {
            Some(x) => Ok(Some(x)),
            None => Err(self.bad(format!("`{key}` must be a number of {unit}, from {least} to {most}"))),
        }
    }

    fn needed(&self, key: &str, unit: &str, least: f64, most: f64) -> Result<f64, String> {
        self.number(key, unit, least, most)?.ok_or_else(|| self.bad(format!("`{key}` is missing, a number of {unit}")))
    }

    /// How far off a point may be, mm.
    fn distance(&self) -> Result<f64, String> {
        self.only(&["tolerance"])?;
        Ok(self.number("tolerance", "mm", 0.0, MAX_COORD)?.unwrap_or(TOLERANCE))
    }

    fn codes(&self) -> Result<Vec<u32>, String> {
        let list = self.given.get("allowed").and_then(Value::as_array).filter(|a| (1..=MAX_CODES).contains(&a.len()));
        let list = list.ok_or_else(|| self.bad(format!("`allowed` must list 1 to {MAX_CODES} EPSG codes, as [\"EPSG:7791\"]")))?;
        let code = |(i, v): (usize, &Value)| {
            let code = crs_param(v).filter(|c| *c > 0);
            let code =
                code.ok_or_else(|| self.bad(format!("number {} of `allowed` isn't an EPSG code, as \"EPSG:7791\" or 7791", i + 1)))?;
            if crs::geographic(code).is_some() {
                return Err(self.bad(format!(
                    "number {} of `allowed` is in longitude and latitude, which no project is: give a projected system, a UTM zone's",
                    i + 1
                )));
            }
            if crs::lookup(code).is_err() {
                return Err(self.bad(format!("number {} of `allowed` isn't a projected map system this version knows", i + 1)));
            }
            Ok(code)
        };
        list.iter().enumerate().map(code).collect()
    }
}

impl Rules {
    /// The rules `v` holds, read from a file's `text` or given as they are; else what to fix.
    fn read(v: &Value, text: Option<&str>) -> Result<Rules, String> {
        let all = v.as_object().ok_or("the file must hold a JSON object of rules")?;
        let mut rules = Rules::default();
        for (name, given) in all {
            let Some(name) = NAMES.iter().find(|n| *n == name) else {
                return Err(format!("{} isn't a rule: {}", unknown(name, None, text), NAMES.join(", ")));
            };
            let given = given.as_object().ok_or_else(|| {
                format!("`{name}` must be an object with at least its `severity`, as {{\"severity\": \"warning\"}}; leave a rule out to not check it")
            })?;
            let r = Rule { name, given, text };
            let severity = r.severity()?;
            match *name {
                "crs" => {
                    r.only(&["allowed"])?;
                    rules.crs = Some((severity, r.codes()?));
                }
                "true_north" => {
                    r.only(&["angle", "tolerance"])?;
                    let angle = r.needed("angle", "degrees, clockwise from project north", -360.0, 360.0)?;
                    rules.true_north = Some((severity, angle, r.needed("tolerance", "degrees", 0.0, 180.0)?));
                }
                "base_at_internal_origin" => rules.base_at_internal_origin = Some((severity, r.distance()?)),
                "base_height" => {
                    r.only(&["min", "max"])?;
                    let (min, max) = (r.number("min", "mm", -MAX_MAP, MAX_MAP)?, r.number("max", "mm", -MAX_MAP, MAX_MAP)?);
                    if min.is_none() && max.is_none() {
                        return Err(r.bad("give `min`, `max` or both, mm"));
                    }
                    if min.zip(max).is_some_and(|(min, max)| min > max) {
                        return Err(r.bad("`min` is above `max`: swap them"));
                    }
                    rules.base_height = Some((severity, min, max));
                }
                "survey_at_shared_zero" => rules.survey_at_shared_zero = Some((severity, r.distance()?)),
                "layers_same_crs" => {
                    r.only(&[])?;
                    rules.layers_same_crs = Some(severity);
                }
                _ => {
                    r.only(&[])?;
                    rules.layers_need_source = Some(severity);
                }
            }
        }
        Ok(rules)
    }

    /// The names of the rules given, in the order they are checked.
    fn names(&self) -> Vec<&'static str> {
        let given = [
            self.crs.is_some(),
            self.true_north.is_some(),
            self.base_at_internal_origin.is_some(),
            self.base_height.is_some(),
            self.survey_at_shared_zero.is_some(),
            self.layers_same_crs.is_some(),
            self.layers_need_source.is_some(),
        ];
        NAMES.into_iter().zip(given).filter_map(|(name, given)| given.then_some(name)).collect()
    }
}

/// The rules in the file at `full`. What is wrong with it is told by its line, never by what it holds: a path may name any
/// file of the machine, and an error reaches whoever gave the path.
fn from_file(full: &Path) -> Result<Rules, String> {
    if !super::has_ext(full, "json") {
        return Err("rules are read from a .json file".into());
    }
    let meta = std::fs::metadata(full).map_err(|e| e.to_string())?;
    // A pipe or a device would keep the reader waiting, or never end.
    if !meta.is_file() {
        return Err("it isn't a file".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(full)
        .and_then(|f| std::io::Read::read_to_end(&mut std::io::Read::take(f, MAX_FILE + 1), &mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(format!("it holds more than {MAX_FILE} bytes, the most a file of rules does"));
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "it isn't UTF-8 text, which JSON is")?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let v: Value =
        serde_json::from_str(text).map_err(|e| format!("it isn't JSON this can read: line {}, column {}", e.line(), e.column()))?;
    serde_json::from_str::<Once>(text)
        .map_err(|e| format!("a key on line {} is given twice in one object: keep the one that is meant", e.line()))?;
    Rules::read(&v, Some(text))
}

/// The reply of `coordinates` with `check`: `m` held against `check`, a rules object or the path of a file of them, which
/// `at` finds on this machine.
pub fn run(m: &Model, check: &Value, at: impl Fn(&str) -> PathBuf) -> Result<Value, String> {
    let rules = match check {
        Value::Object(_) => Rules::read(check, None).map_err(|e| format!("`check`: {e}"))?,
        Value::String(path) => from_file(&at(path)).map_err(|e| format!("`check`: {path}: {e}"))?,
        _ => return Err("`check` must be a rules object, or the path of a .json file of one".into()),
    };
    let drawings = drawings(m);
    let mut findings = Vec::new();
    setup(m, &rules, &drawings, &mut findings);
    layers(m, &rules, &drawings, &mut findings);
    let rows: Vec<Value> = drawings.iter().map(|d| d.json(m.site())).collect();
    Ok(json!({"checked": rules.names(), "findings": findings, "layers": rows}))
}

fn finding(rule: &str, severity: Severity, found: String, fix: String) -> Value {
    json!({"rule": rule, "severity": severity.name(), "found": found, "fix": fix})
}

/// `x` without the digits arithmetic leaves past the thousandth.
fn short(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0 + 0.0
}

fn length(p: P3) -> f64 {
    p.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// The project's map system as a code; else what is there instead.
fn system(site: &Georeference) -> Result<u32, String> {
    match site.crs.trim() {
        "" => Err("the project has no map system".into()),
        name => crs::code(name)
            .ok_or_else(|| format!("the project's map system, `{name}`, isn't an EPSG code: no map system it can be held to")),
    }
}

/// The `location` command that gives the active site `value` under `key`, as it is typed: without `name` it only lists.
fn on_site(m: &Model, key: &str, value: Value) -> String {
    format!("`location {}`", json!({"name": m.coordinates.active, key: value}))
}

/// The code all of `codes` are, if there is one.
fn only_one(mut codes: impl Iterator<Item = u32>) -> Option<u32> {
    let first = codes.next()?;
    codes.all(|c| c == first).then_some(first)
}

/// The `location` command that names `code` as the project's system; when which one isn't known, what to put in it.
fn name_crs(m: &Model, code: Option<u32>, allowed: Option<&[u32]>) -> String {
    let typed = on_site(m, "crs", json!(code.map_or("EPSG:…".into(), |c| format!("EPSG:{c}"))));
    let choose =
        if code.is_none() && allowed.is_some() { " with the code of one of those allowed, the one its coordinates are in" } else { "" };
    typed + choose
}

/// How to give the project a map system: the one its maps were made for, else the only one the rules allow.
fn set_crs(m: &Model, rules: &Rules, drawings: &[Drawing]) -> String {
    let allowed = rules.crs.as_ref().map(|(_, codes)| codes.as_slice());
    let made = only_one(drawings.iter().filter_map(|d| Some(d.header.as_ref()?.target_crs)));
    let code = match allowed {
        Some(codes) => made.filter(|c| codes.contains(c)).or_else(|| only_one(codes.iter().copied())),
        None => made,
    };
    format!("set the project's map system: {}; `georeference` with `search` finds one by place", name_crs(m, code, allowed))
}

/// The rules on the project itself: its active site and its two points.
fn setup(m: &Model, rules: &Rules, drawings: &[Drawing], out: &mut Vec<Value>) {
    let (site, co) = (m.site(), &m.coordinates);
    if let Some((severity, allowed)) = &rules.crs {
        let list = allowed.iter().map(|c| spelled(*c)).collect::<Vec<_>>().join(", ");
        match system(site) {
            Err(why) => out.push(finding("crs", *severity, format!("{why}; the rules allow {list}"), set_crs(m, rules, drawings))),
            Ok(code) if !allowed.contains(&code) => {
                let near: BTreeSet<u32> = allowed.iter().copied().filter(|a| crs::same_grid(*a, code)).collect();
                let on: String = near.iter().map(|a| format!("; EPSG:{a} is its grid on another frame")).collect();
                // Another grid's code would put the project's numbers elsewhere in the world.
                let pick = if near.is_empty() { only_one(allowed.iter().copied()) } else { only_one(near.into_iter()) };
                out.push(finding(
                    "crs",
                    *severity,
                    format!("the project is in {}; the rules allow {list}{on}", spelled(code)),
                    format!(
                        "agree the system with the survey, then {}: it names the system and converts no coordinate",
                        name_crs(m, pick, Some(allowed))
                    ),
                ));
            }
            Ok(_) => {}
        }
    }
    if let Some((severity, angle, tolerance)) = rules.true_north {
        // Round the circle: 359.9 and -0.1 are one, and 0.2 from 0.1.
        let off = ((site.rotation - angle + 180.0).rem_euclid(360.0) - 180.0).abs();
        if off > tolerance + SAME_ANGLE {
            out.push(finding(
                "true_north",
                severity,
                format!(
                    "true north is {}° clockwise from project north; the rules want {angle}°, within {tolerance}°, and it is {}° off",
                    short(site.rotation),
                    short(off)
                ),
                format!("{} turns the project, if the survey says so (degrees, clockwise positive)", on_site(m, "angle", json!(angle))),
            ));
        }
    }
    if let Some((severity, tolerance)) = rules.base_at_internal_origin {
        let off = length(co.base);
        if off > tolerance + SAME_LENGTH {
            out.push(finding(
                "base_at_internal_origin",
                severity,
                format!(
                    "the Project Base Point is {} mm from the internal origin, at {:?}; the rules want it within {tolerance} mm",
                    short(off),
                    co.base.map(short)
                ),
                "`coordinates {\"base\": [0, 0, 0]}`; no geometry moves, but elevations and spots that measure from it read otherwise"
                    .into(),
            ));
        }
    }
    if let Some((severity, min, max)) = rules.base_height {
        let height = site.to_shared(co.base)[2];
        if min.is_some_and(|min| height < min - SAME_LENGTH) || max.is_some_and(|max| height > max + SAME_LENGTH) {
            let range = match (min, max) {
                (Some(min), Some(max)) => format!("from {min} to {max} mm"),
                (Some(min), None) => format!("{min} mm or more"),
                (_, max) => format!("{} mm or less", max.unwrap_or_default()),
            };
            out.push(finding(
                "base_height",
                severity,
                format!("the Project Base Point's shared elevation is {} mm; the rules want {range}", short(height)),
                "check it with the survey: `location` with `shift` ([0, 0, dz], mm) raises or lowers the project, \
                 `coordinates` with `base` moves the point alone"
                    .into(),
            ));
        }
    }
    if let Some((severity, tolerance)) = rules.survey_at_shared_zero {
        let at = site.to_shared(co.survey);
        let off = length(at);
        if off > tolerance + SAME_LENGTH {
            let zero = site.to_internal([0.0; 3]).map(short);
            let fix = if zero.iter().all(|x| x.abs() <= MAX_COORD) {
                format!(
                    "`coordinates {}` moves the point alone there; the building stays where it is in the world",
                    json!({"survey": zero})
                )
            } else {
                format!(
                    "the shared zero is {:.0} km from the project, and a point stands within {:.0} km: this rule is for shared \
                     coordinates that start near the site, not for a map's",
                    length(zero) / 1e6,
                    MAX_COORD / 1e6
                )
            };
            out.push(finding(
                "survey_at_shared_zero",
                severity,
                format!(
                    "the Survey Point is {} mm from the shared zero, at {:?}; the rules want it within {tolerance} mm",
                    short(off),
                    at.map(short)
                ),
                fix,
            ));
        }
    }
}

/// A drawing the project holds, with where it is placed and, for a map's, its provenance line.
struct Drawing<'a> {
    name: &'a str,
    cad: Option<&'a Cad>,
    placed: Vec<(Id, &'a CadImport)>,
    header: Option<Header>,
}

/// Every drawing imported, by name.
fn drawings(m: &Model) -> Vec<Drawing<'_>> {
    let mut placed: BTreeMap<&str, Vec<(Id, &CadImport)>> = BTreeMap::new();
    for (id, e) in &m.elements {
        if let Element::CadImport(ci) = e {
            placed.entry(&ci.cad).or_default().push((*id, ci));
        }
    }
    let of = |(name, placed)| {
        let cad = m.cads.get(name);
        Drawing { name, cad, placed, header: cad.and_then(|c| Header::read(c.head())) }
    };
    placed.into_iter().map(of).collect()
}

/// How a map drawing stands to the project's system `now`, and whether its file's numbers are in it, untouched.
fn standing(h: &Header, now: &Result<u32, String>) -> (bool, String) {
    let (from, made) = (h.source_crs, h.target_crs);
    let now = match now {
        Ok(now) => *now,
        Err(why) => return (false, format!("its drawing was made for {}, and {why}", spelled(made))),
    };
    if made != now && !crs::same_grid(made, now) {
        let then = "it isn't where the project's system puts it";
        return (false, format!("its drawing was made for {} and the project is now in {}: {then}", spelled(made), spelled(now)));
    }
    if h.converted {
        let mut says = format!("converted from {} to {} when it was brought in", spelled(from), spelled(made));
        if made != now {
            says +=
                &format!(", and the project is now in {}: one grid on two frames, which may differ by decimetres or more", spelled(now));
        }
        return (false, says);
    }
    // The numbers are the file's own, whichever frame of the grid the project was in when they came.
    if from != now {
        return (false, one_grid(from, now));
    }
    (true, "in the project's map system, its numbers untouched".into())
}

/// The rules on the maps brought in. A plain drawing declares no system and no source: it is listed, and breaks none.
fn layers(m: &Model, rules: &Rules, drawings: &[Drawing], out: &mut Vec<Value>) {
    let now = system(m.site());
    let maps = || drawings.iter().filter_map(|d| Some((d, d.header.as_ref()?)));
    let of = |d: &Drawing, rule: &str, severity: Severity, found: String, fix: String| {
        let mut f = finding(rule, severity, format!("map `{}`: {found}", d.name), fix);
        f["cad"] = json!(d.name);
        f["ids"] = json!(d.ids());
        f
    };
    match (rules.layers_same_crs, &now) {
        (Some(severity), Err(why)) if maps().next().is_some() => {
            let found = format!("{why}, so whether the maps are in it can't be told");
            out.push(finding("layers_same_crs", severity, found, set_crs(m, rules, drawings)));
        }
        (Some(severity), Ok(code)) => {
            for (d, h) in maps() {
                let (same, says) = standing(h, &now);
                if !same {
                    let fix = if h.target_crs == *code || (!h.converted && crs::same_grid(h.target_crs, *code)) {
                        format!("for survey work, bring in the file in EPSG:{code}, from its publisher or converted in a GIS program")
                    } else {
                        "bring its file in again, or put the project back in the system it was made for".into()
                    };
                    out.push(of(d, "layers_same_crs", severity, says, fix));
                }
            }
        }
        _ => {}
    }
    if let Some(severity) = rules.layers_need_source {
        for (d, h) in maps().filter(|(_, h)| h.source.as_deref().is_none_or(str::is_empty)) {
            let found = format!("it names no source (its file was `{}`)", h.file);
            let fix = "bring its file in again with `source` (and `licence` and `date`)".into();
            out.push(of(d, "layers_need_source", severity, found, fix));
        }
    }
}

impl Drawing<'_> {
    fn ids(&self) -> Vec<Id> {
        self.placed.iter().map(|(id, _)| *id).collect()
    }

    /// How far the drawing stands from where `site` puts its coordinates, mm: the most of its placements, by the corners of
    /// its bulk. A map's drawing is in metres.
    fn off(&self, site: &Georeference) -> Option<f64> {
        let [lo, hi] = self.cad?.bulk()?;
        let corners = [lo, crate::geom::P2(hi.0, lo.1), hi, crate::geom::P2(lo.0, hi.1)];
        let far = |ci: &CadImport| {
            let place = cad_place(ci);
            corners
                .iter()
                .map(|p| {
                    let [x, y, _] = site.to_internal([p.0 * 1000.0, p.1 * 1000.0, 0.0]);
                    place(*p).dist(crate::geom::P2(x, y))
                })
                .fold(0.0, f64::max)
        };
        self.placed.iter().map(|(_, ci)| far(ci)).reduce(f64::max)
    }

    /// Its row of the reply: what its provenance line says, or that it has none.
    fn json(&self, site: &Georeference) -> Value {
        let file = self.cad.map(Cad::source);
        let Some(h) = &self.header else {
            return json!({
                "kind": "cad", "cad": self.name, "ids": self.ids(), "file": file,
                "says": "a plain drawing, with no declared map system or source",
            });
        };
        let now = system(site);
        let (_, mut says) = standing(h, &now);
        let code = |code: u32| json!({"code": code, "name": crs::name(code)});
        let mut row = json!({
            "kind": "map", "cad": self.name, "ids": self.ids(), "file": h.file,
            "file_crs": code(h.source_crs), "drawn_crs": code(h.target_crs), "converted": h.converted,
            "layer_by": h.layer_by, "source": h.source, "licence": h.licence, "date": h.date,
        });
        // In another system, how far off it is can't be told.
        let comparable = now.is_ok_and(|now| now == h.target_crs || crs::same_grid(now, h.target_crs));
        if let Some(off) = self.off(site).filter(|_| comparable) {
            let off = off.round();
            row["off_mm"] = json!(off);
            if off > TOLERANCE {
                says +=
                    &format!("; it stands {off} mm from where its coordinates put it: it was moved, or the project was after it came in");
            }
        }
        row["says"] = json!(says);
        row
    }
}
