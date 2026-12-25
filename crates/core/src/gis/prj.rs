//! A Shapefile's .prj: the map system its numbers are in, as well-known text, whose first form (WKT 1) OGC's Coordinate
//! Transformation Services specification (01-009) describes. Two spellings are common: OGC's, with EPSG's names and often its
//! codes, and ESRI's, with names of its own (`RDN2008_UTM_Zone_32N`) and no codes. A code is believed when it is the whole
//! system's, not one of its parts', and none of the text's numbers contradicts it; the projection's name isn't compared, which
//! programs spell in more ways than this knows. A name is believed only when the frame,
//! the projection, its parameters and the unit are those EPSG's dataset has for the system of that name.

use std::collections::BTreeMap;

use super::{clean, spelled};
use crate::crs;

/// How deep its brackets go at most.
const MAX_DEEP: usize = 16;

/// The EPSG code of the system `text` names, or why it names none this can tell: words to follow "the file:".
pub fn read(text: &str) -> Result<u32, String> {
    let roots = parse(text).unwrap_or_default();
    let Some(system) = horizontal(&roots) else { return Err("its .prj isn't a map system this reads".into()) };
    let called = clean(system.name(), 80);
    // A code this version doesn't know leaves it to the name.
    let code = system.code();
    if let Some(code) = code.filter(|code| crs::known(*code)) {
        let own = crs::wkt(code).and_then(parse);
        return match own.as_deref().and_then(horizontal).is_some_and(|own| !agree(system, own, false)) {
            true => Err(format!("its .prj says it is {}, but the rest of it isn't that system's", spelled(code))),
            false => Ok(code),
        };
    }
    let projected = system.is("PROJCS");
    let name = fold(system.name());
    let frames = system.frame().map(Node::frame_names).unwrap_or_default();
    // The best match, one of the whole name before one of a part of it, and the first of that name that isn't the same.
    let mut found: Option<(bool, u32)> = None;
    let mut unlike = None;
    for code in 0..=u32::from(u16::MAX) {
        let Some(wkt) = crs::wkt(code).filter(|w| w.starts_with(if projected { "PROJCS[" } else { "GEOGCS[" })) else { continue };
        let theirs = wkt.split('"').nth(1).unwrap_or_default();
        let whole = fold(theirs) == name;
        // ESRI leaves the frame out of a few grids' names (`British_National_Grid`), and names frames by their datum.
        let part = match projected {
            true => theirs.split_once(" / ").is_some_and(|(_, grid)| fold(grid) == name),
            false => wkt.split('"').nth(3).is_some_and(|datum| frames.contains(&fold(datum))),
        };
        if !(whole || part) || found.is_some_and(|(partly, _)| partly <= !whole) {
            continue;
        }
        let same = parse(wkt).is_some_and(|own| horizontal(&own).is_some_and(|own| agree(system, own, true)));
        if same {
            found = Some((!whole, code));
        } else if unlike.is_none() {
            unlike = Some(code);
        }
    }
    match (found, unlike) {
        (Some((_, code)), _) => Ok(code),
        (None, Some(code)) => Err(format!("its .prj calls it `{called}`, but its numbers aren't those of {}", spelled(code))),
        (None, None) => Err(match code {
            Some(code) => format!("its .prj calls it `{called}`, EPSG:{code}, which this version doesn't know"),
            None => format!("its .prj calls it `{called}`, which isn't a system this version knows by that name"),
        }),
    }
}

/// Metres to the unit of the heights, when `text` says a system for them.
pub fn height_unit(text: &str) -> Option<f64> {
    let roots = parse(text)?;
    let vertical = |n: &&Node| n.is("VERTCS") || n.is("VERT_CS");
    let found = roots.iter().find(vertical).or_else(|| roots.iter().flat_map(Node::nodes).find(vertical))?;
    found.child("UNIT")?.number()
}

/// The system in plan among `roots`: alone, with one for heights after it as ESRI writes it, or in a pair of the two.
fn horizontal(roots: &[Node]) -> Option<&Node> {
    let plan = |n: &&Node| n.is("PROJCS") || n.is("GEOGCS");
    let first = roots.first()?;
    if first.is("COMPD_CS") { first.nodes().find(plan) } else { Some(first).filter(plan) }
}

/// A name with its case, punctuation and the words one spelling has and the other hasn't left out, and a year of the 1900s as its
/// last two digits: `ETRS_1989_UTM_Zone_32N` and `ETRS89 / UTM zone 32N` are one.
fn fold(name: &str) -> String {
    let name = name.to_ascii_lowercase();
    let words = name.split(|c: char| !(c.is_alphanumeric() || c == '+')).filter(|w| !w.is_empty()).enumerate();
    words
        .filter(|(i, w)| !(matches!(*w, "zone" | "datum") || *i == 0 && matches!(*w, "gcs" | "d")))
        .map(|(_, w)| w.strip_prefix("19").filter(|y| y.len() == 2 && y.bytes().all(|b| b.is_ascii_digit())).unwrap_or(w))
        .collect()
}

/// Whether a length, a scale or a unit of a file, `a`, is the dataset's `b`: they are written with more digits or fewer.
fn close(a: f64, b: f64) -> bool {
    a.is_finite() && (a - b).abs() <= 1e-9 * a.abs().max(1.0)
}

/// [`close`] of two angles: programs round them, and a ten-millionth of a degree is a centimetre on the ground.
fn aligned(a: f64, b: f64) -> bool {
    a.is_finite() && (a - b).abs() <= 1e-7
}

/// [`close`] of two inverse flattenings: GRS 80's and WGS 84's, a tenth of a millimetre apart at the pole, are one, since the
/// dataset has one of them for some systems that are on the other.
fn as_flat(a: f64, b: f64) -> bool {
    a.is_finite() && (a - b).abs() <= 1e-8 * a.abs().max(1.0)
}

/// Whether `a`, of a file, and `b`, of the dataset, are one system. `whole` asks for everything in either to be in the other,
/// or to say nothing by being absent; without it, what is in both mustn't differ.
fn agree(a: &Node, b: &Node, whole: bool) -> bool {
    let both = |x: Option<f64>, y: Option<f64>, one: fn(f64, f64) -> bool| x.zip(y).map_or(!whole, |(x, y)| one(x, y));
    let (Some(f), Some(g)) = (a.frame(), b.frame()) else { return false };
    let shape = |n: &Node, i: usize| n.child("DATUM").and_then(|d| d.child("SPHEROID")).and_then(|s| s.numbers().nth(i));
    let unit = |n: &Node| n.child("UNIT").and_then(Node::number);
    let framed = both(shape(f, 0), shape(g, 0), close)
        && both(shape(f, 1), shape(g, 1), as_flat)
        && both(f.child("PRIMEM").and_then(Node::number), g.child("PRIMEM").and_then(Node::number), aligned)
        && both(unit(f), unit(g), close)
        && (!whole || f.frame_names().iter().any(|n| g.frame_names().contains(n)));
    if !framed || a.is("PROJCS") != b.is("PROJCS") {
        return false;
    }
    if !a.is("PROJCS") {
        return true;
    }
    let (p, q) = (Projection::of(a), Projection::of(b));
    let absent = |name: &str| match name {
        "scalefactor" => Some(1.0),
        "falseeasting" | "falsenorthing" | "lat" | "lon" => Some(0.0),
        _ => None,
    };
    let one = |name: &String| {
        let (x, y) = (p.numbers.get(name).copied(), q.numbers.get(name).copied());
        let one = if matches!(name.as_str(), "lat" | "lon" | "azimuth" | "rectifiedgridangle") { aligned } else { close };
        if whole { both(x.or(absent(name)), y.or(absent(name)), one) } else { both(x, y, one) }
    };
    let parallels = p.parallels.len() == q.parallels.len() && p.parallels.iter().zip(&q.parallels).all(|(x, y)| aligned(*x, *y));
    both(unit(a), unit(b), close)
        && p.numbers.keys().chain(q.numbers.keys()).all(one)
        && (parallels || !whole && p.parallels.len() != q.parallels.len())
        && (!whole || p.method == q.method)
}

/// A projection by one name for each thing that OGC and ESRI name differently.
struct Projection {
    method: String,
    numbers: BTreeMap<String, f64>,
    /// Its standard parallels, in order of latitude: the two are given either way round.
    parallels: Vec<f64>,
}

impl Projection {
    fn of(system: &Node) -> Projection {
        let plain = |s: &str| -> String { s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect() };
        let method = match plain(system.child("PROJECTION").map_or("", Node::name)).as_str() {
            "lambertconformalconic1sp" | "lambertconformalconic2sp" => "lambertconformalconic".into(),
            "albersconicequalarea" => "albers".into(),
            "doublestereographic" => "obliquestereographic".into(),
            "gausskruger" => "transversemercator".into(),
            m => m.to_string(),
        };
        let (mut numbers, mut parallels) = (BTreeMap::new(), Vec::new());
        for p in system.nodes().filter(|n| n.is("PARAMETER")) {
            // One without a number is like no other.
            let value = p.number().unwrap_or(f64::NAN);
            match plain(p.name()).as_str() {
                "standardparallel1" | "standardparallel2" => parallels.push(value),
                "centralmeridian" | "longitudeoforigin" | "longitudeofcenter" => _ = numbers.insert("lon".into(), value),
                "latitudeoforigin" | "latitudeofcenter" => _ = numbers.insert("lat".into(), value),
                name => _ = numbers.insert(name.into(), value),
            }
        }
        parallels.sort_by(f64::total_cmp);
        // A cone that touches at one parallel has it as its latitude of origin; ESRI gives it twice.
        let lat = numbers.get("lat").copied();
        if method == "lambertconformalconic" && parallels.len() == 1 && parallels.first().copied() == lat {
            parallels.clear();
        }
        // A grid turned back by as much as its line is turned: ESRI leaves it to be understood.
        if numbers.get("rectifiedgridangle") == numbers.get("azimuth") {
            numbers.remove("rectifiedgridangle");
        }
        Projection { method, numbers, parallels }
    }
}

// ---------- the text ----------

/// `WORD["name",1,…]`.
struct Node {
    word: String,
    args: Vec<Arg>,
}

enum Arg {
    Text(String),
    Number(f64),
    /// A bare word, as an axis's direction.
    Word,
    Node(Node),
}

impl Node {
    fn is(&self, word: &str) -> bool {
        self.word.eq_ignore_ascii_case(word)
    }

    fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.args.iter().filter_map(|a| if let Arg::Node(n) = a { Some(n) } else { None })
    }

    fn child(&self, word: &str) -> Option<&Node> {
        self.nodes().find(|n| n.is(word))
    }

    fn texts(&self) -> impl Iterator<Item = &str> {
        self.args.iter().filter_map(|a| if let Arg::Text(t) = a { Some(t.as_str()) } else { None })
    }

    fn name(&self) -> &str {
        self.texts().next().unwrap_or_default()
    }

    fn numbers(&self) -> impl Iterator<Item = f64> {
        self.args.iter().filter_map(|a| if let Arg::Number(n) = a { Some(*n) } else { None })
    }

    fn number(&self) -> Option<f64> {
        self.numbers().next()
    }

    /// EPSG's code for the whole of it.
    fn code(&self) -> Option<u32> {
        let own = self.child("AUTHORITY").filter(|a| a.name().eq_ignore_ascii_case("EPSG"))?;
        own.texts().nth(1).and_then(|t| t.trim().parse().ok()).or_else(|| own.number().filter(|n| n.fract() == 0.0).map(|n| n as u32))
    }

    /// The longitude and latitude it is on: itself, or a grid's.
    fn frame(&self) -> Option<&Node> {
        if self.is("GEOGCS") { Some(self) } else { self.child("GEOGCS") }
    }

    /// The names it goes by as a frame, its own and its datum's.
    fn frame_names(&self) -> Vec<String> {
        [Some(self), self.child("DATUM")].into_iter().flatten().map(|n| fold(n.name())).filter(|n| !n.is_empty()).collect()
    }
}

/// The systems `text` is, one or more with commas between; none when it isn't well-known text, all of it.
fn parse(text: &str) -> Option<Vec<Node>> {
    let text = text.trim_matches(|c: char| c.is_whitespace() || matches!(c, '\u{feff}' | '\0'));
    let mut p = Parser { left: text };
    let mut roots = vec![p.node(0)?];
    while p.eat(',') {
        roots.push(p.node(0)?);
    }
    p.left.is_empty().then_some(roots)
}

struct Parser<'a> {
    left: &'a str,
}

impl<'a> Parser<'a> {
    /// Passes over blanks and then `c`, if it is next.
    fn eat(&mut self, c: char) -> bool {
        self.left = self.left.trim_start();
        let rest = self.left.strip_prefix(c);
        self.left = rest.unwrap_or(self.left);
        rest.is_some()
    }

    fn word(&mut self) -> &'a str {
        self.left = self.left.trim_start();
        let end = self.left.find(|c: char| !(c.is_ascii_alphanumeric() || "_+-.".contains(c))).unwrap_or(self.left.len());
        let (word, rest) = self.left.split_at(end);
        self.left = rest;
        word
    }

    fn node(&mut self, deep: usize) -> Option<Node> {
        let word = self.word();
        if word.is_empty() || !(self.eat('[') || self.eat('(')) {
            return None;
        }
        self.args(word, deep)
    }

    /// The rest of node `word`, whose bracket is open.
    fn args(&mut self, word: &str, deep: usize) -> Option<Node> {
        if deep >= MAX_DEEP {
            return None;
        }
        let mut args = Vec::new();
        loop {
            args.push(self.arg(deep)?);
            if self.eat(']') || self.eat(')') {
                return Some(Node { word: word.to_string(), args });
            }
            if !self.eat(',') {
                return None;
            }
        }
    }

    fn arg(&mut self, deep: usize) -> Option<Arg> {
        if self.eat('"') {
            let mut text = String::new();
            loop {
                let (part, rest) = self.left.split_once('"')?;
                text.push_str(part);
                // A quote in a name is written twice.
                let Some(more) = rest.strip_prefix('"') else {
                    self.left = rest;
                    return Some(Arg::Text(text));
                };
                text.push('"');
                self.left = more;
            }
        }
        let word = self.word();
        if word.is_empty() {
            return None;
        }
        if self.eat('[') || self.eat('(') {
            return self.args(word, deep + 1).map(Arg::Node);
        }
        Some(word.parse().map_or(Arg::Word, Arg::Number))
    }
}
