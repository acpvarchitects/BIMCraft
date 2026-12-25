//! A Shapefile, read by ESRI's public description of it (ESRI Shapefile Technical Description, July 1998): a header of 100
//! bytes and records of one shape each, lengths in words of 16 bits, the file's bookkeeping big-endian and the shapes
//! little-endian. The features' properties are in a .dbf beside it, a row for each record in the same order ([`dbf`]), and
//! the map system in a .prj ([`prj`]). A .shx says where each record begins: a program that shortens a shape in place leaves
//! bytes of no record behind it, and one that writes it again at the end leaves the old one. Measures (M) aren't read. Every count is held against the bytes there are before any memory is
//! taken for it.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    Dataset, Feature, FileCrs, Geometry, MAX_FEATURES, MAX_FIELDS, MAX_NAME, MAX_POINTS, Point, clean, count, dbf, line, no_property, prj,
    ring,
};
use crate::dxf::MAX_FILE_COORD;
use crate::memory::Budget;

/// A file beside a .shp: none when there isn't one, and why it can't be read when there is and it can't.
pub type Side<'a> = Option<Result<&'a [u8], &'a str>>;

/// The files beside a .shp.
#[derive(Clone, Copy, Default)]
pub struct Beside<'a> {
    pub shx: Side<'a>,
    pub dbf: Side<'a>,
    pub cpg: Side<'a>,
    pub prj: Side<'a>,
}

/// The features `shp` holds, each with the value of its field `layer_by` when one is asked for; or what's wrong with it.
pub fn read(shp: &[u8], beside: &Beside, layer_by: Option<&str>, budget: &Budget) -> Result<Dataset, String> {
    let (records, note) = records(shp, beside.shx.and_then(Result::ok))?;
    let mut notes: Vec<String> = note.into_iter().collect();
    let says = says(shp);
    if shp.len() > says {
        notes.push(format!("its header says it is {says} bytes long and has {}: what is past them wasn't read", shp.len()));
    }
    let locked = |ext: &str, why: &str| format!("its .{ext} can't be read ({why})");
    let table = match beside.dbf {
        None => Err("it has no .dbf beside it".to_string()),
        Some(Err(why)) => Err(locked("dbf", why)),
        Some(Ok(bytes)) => dbf::read(bytes),
    };
    let table = table.and_then(|t| match t.count {
        n if n == records.len() => Ok(t),
        n => Err(format!("its .dbf has {n} rows for its {} shapes, so which is whose can't be told", records.len())),
    });
    let table = match (table, layer_by) {
        (Ok(t), _) => Some(t),
        (Err(e), Some(_)) => return Err(format!("{e}, and `layer_by` names layers by its fields")),
        (Err(e), None) => {
            notes.push(format!("{e}: its features come without properties"));
            None
        }
    };
    if let (Some(_), Some(Err(why))) = (&table, beside.cpg) {
        notes.push(locked("cpg", why));
    }
    let mut text = table.as_ref().map(|t| t.text(beside.cpg.and_then(Result::ok)));
    let mut fields = BTreeSet::new();
    let mut by = None;
    if let (Some(t), Some(text)) = (&table, &mut text) {
        for f in &t.fields {
            let name = f.name(text);
            if by.is_none() && layer_by == Some(name.as_str()) {
                by = Some(f);
            }
            if fields.len() < MAX_FIELDS {
                fields.insert(clean(&name, MAX_NAME));
            }
        }
    }
    if let Some(asked) = layer_by {
        match by {
            None => return Err(no_property(asked, &fields)),
            Some(f) if !dbf::Table::names_layers(f) => {
                return Err(format!(
                    "a layer is named by a field of text, a number, a date or a logical, and `{}` is none of them",
                    clean(asked, MAX_NAME)
                ));
            }
            Some(_) => {}
        }
    }

    let mut r = Reader { points: 0, left_out: BTreeMap::new() };
    let mut features = Vec::with_capacity(records.len());
    for (i, content) in records.into_iter().enumerate() {
        budget.check()?;
        if table.as_ref().is_some_and(|t| t.deleted(i)) {
            count(&mut r.left_out, "a feature whose row is deleted");
            continue;
        }
        let parts = r.shape(content).map_err(|e| format!("feature {}: {e}", i + 1))?;
        let layer = match (&table, by, &mut text) {
            (Some(t), Some(f), Some(text)) => t.value(i, f, text),
            _ => None,
        };
        features.push(Feature { layer, parts });
    }
    notes.extend(text.and_then(|t| t.note()));

    let mut data = Dataset { features, crs: FileCrs::Unknown, fields, left_out: r.left_out, notes, unnamed: None };
    let prj = match beside.prj {
        None => return Ok(data),
        Some(Err(why)) => {
            data.unnamed = Some(locked("prj", why));
            return Ok(data);
        }
        Some(Ok(bytes)) => String::from_utf8_lossy(bytes),
    };
    match prj::read(&prj) {
        Ok(code) => data.crs = FileCrs::Named(code),
        Err(why) => data.unnamed = Some(why),
    }
    if data.heights() && prj::height_unit(&prj).is_some_and(|m| (m - 1.0).abs() > 1e-9) {
        data.notes.push("its heights are read as metres, though its .prj gives them in another unit".into());
    }
    Ok(data)
}

fn u32_le(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..)?.first_chunk().map(|b| u32::from_le_bytes(*b))
}

fn u32_be(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..)?.first_chunk().map(|b| u32::from_be_bytes(*b))
}

/// The number at byte `at`; what isn't there is no number.
fn f64_le(b: &[u8], at: usize) -> f64 {
    b.get(at..).and_then(|b| b.first_chunk()).map_or(f64::NAN, |b| f64::from_le_bytes(*b))
}

/// `n` words of 16 bits, in bytes.
fn words(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX).saturating_mul(2)
}

/// How long `shp` says it is, bytes.
fn says(shp: &[u8]) -> usize {
    words(u32_be(shp, 24).unwrap_or(0))
}

/// The contents of `shp`'s records, in order: where its index `shx` has them, else as they lie; and a note on what of it no
/// record of the index holds.
fn records<'a>(shp: &'a [u8], shx: Option<&[u8]>) -> Result<(Vec<&'a [u8]>, Option<String>), String> {
    if shp.len() < 100 || u32_be(shp, 0) != Some(9994) {
        return Err("it isn't a Shapefile's .shp".into());
    }
    let says = says(shp);
    let whole = shp.get(..says).ok_or_else(|| format!("it is cut short: it says it is {says} bytes long and has {}", shp.len()))?;
    let left = whole.get(100..).ok_or("it is cut short: it says it is shorter than its own header")?;
    let Some((found, held)) = shx.and_then(|shx| indexed(whole, shx)) else { return Ok((in_line(left)?.0, None)) };
    let loose = left.len().saturating_sub(held);
    if loose == 0 {
        return Ok((found, None));
    }
    // An index older than its file leaves out what was added since, and the records still lie in line, counted. What an editor
    // left in the file breaks the line or the count.
    match in_line(left) {
        Ok((all, true)) if all.len() > found.len() => Ok((all, None)),
        _ => Ok((
            found,
            Some(format!(
                "{loose} bytes of it are in no shape its .shx lists, as an editor leaves an old shape's, and weren't read: if a shape is \
                 missing, save it again in a GIS program"
            )),
        )),
    }
}

/// The contents of the records that lie one after another in `left`, and whether they are counted, from 1 or from 0.
fn in_line(mut left: &[u8]) -> Result<(Vec<&[u8]>, bool), String> {
    let mut out: Vec<&[u8]> = Vec::new();
    // Records are numbered from 1; some programs count from 0, or write one number in all of them.
    let first = u32_be(left, 0).unwrap_or(1);
    let (mut counted, mut alike) = (first <= 1, true);
    while !left.is_empty() {
        let i = out.len();
        if i >= MAX_FEATURES {
            return Err(format!("it holds more than {MAX_FEATURES} features; clip it to the site in a GIS program first"));
        }
        let past = || format!("feature {}: its record runs past the end of the file, read without a .shx that fits it", i + 1);
        let (number, long) = u32_be(left, 0).zip(u32_be(left, 4)).ok_or_else(past)?;
        counted &= u32::try_from(i).ok().and_then(|i| i.checked_add(first)) == Some(number);
        alike &= number == first;
        let rest = left.get(8..).unwrap_or_default();
        let (content, rest) = rest.split_at_checked(words(long)).ok_or_else(past)?;
        out.push(content);
        left = rest;
    }
    if !(counted || alike) {
        // An editor that writes a shape again at the end leaves the old one in its place: neither the shapes nor their rows
        // could be told by their order.
        return Err(
            "its records are out of order, as an editor leaves them, and no .shx that fits it is beside it: put its own there, or \
                    open it in a GIS program and save it again"
                .into(),
        );
    }
    Ok((out, counted))
}

/// The contents of the records of `shp` in the order of its index `shx`, and how many bytes the records are; none when the index
/// isn't one, or isn't this file's.
fn indexed<'a>(shp: &'a [u8], shx: &[u8]) -> Option<(Vec<&'a [u8]>, usize)> {
    if u32_be(shx, 0) != Some(9994) {
        return None;
    }
    let (entries, rest) = shx.get(100..says(shx))?.as_chunks::<8>();
    if !rest.is_empty() || entries.len() > MAX_FEATURES {
        return None;
    }
    let mut places = Vec::with_capacity(entries.len());
    let mut one = |e: &[u8; 8]| {
        let (at, long) = (u32_be(e, 0)?, u32_be(e, 4)?);
        if (at, long) == (0, 0) {
            // How a shape that was never written is marked: a null one.
            let none: &[u8] = &[0; 4];
            return Some(none);
        }
        let record = shp.get(words(at)..).filter(|_| at >= 50)?;
        if u32_be(record, 4) != Some(long) {
            return None;
        }
        let content = record.get(8..)?.get(..words(long))?;
        places.push((words(at), words(at) + 8 + content.len()));
        Some(content)
    };
    let found = entries.iter().map(&mut one).collect::<Option<Vec<_>>>()?;
    places.sort_unstable();
    // Two shapes can't share a byte.
    let apart = places.iter().zip(places.iter().skip(1)).all(|(a, b)| a.1 <= b.0);
    apart.then(|| (found, places.iter().map(|(from, to)| to - from).sum()))
}

struct Reader {
    points: usize,
    left_out: BTreeMap<String, usize>,
}

impl Reader {
    /// What the record holding `b` draws.
    fn shape(&mut self, b: &[u8]) -> Result<Vec<Geometry>, String> {
        let short = "its record is cut short";
        let kind = u32_le(b, 0).ok_or(short)?;
        // A type is one of the plain ones, or it and 10 with heights and measures, or it and 20 with measures alone.
        let high = matches!(kind, 11 | 13 | 15 | 18);
        let part = match kind {
            0 => {
                count(&mut self.left_out, "a feature with no geometry");
                return Ok(Vec::new());
            }
            31 => {
                count(&mut self.left_out, "a MultiPatch, a surface in 3D");
                return Ok(Vec::new());
            }
            1 | 11 | 21 => {
                if b.len() < if high { 28 } else { 20 } {
                    return Err(short.into());
                }
                Geometry::Points(self.positions(b, 1, 4, high.then_some(20))?)
            }
            8 | 18 | 28 => {
                let n = u32_le(b, 36).ok_or(short)?;
                Geometry::Points(self.block(b, 40, n, high)?)
            }
            3 | 13 | 23 | 5 | 15 | 25 => {
                let (parts, n) = u32_le(b, 36).zip(u32_le(b, 40)).ok_or(short)?;
                // Both counts are 32 bits long: 44 bytes and four for each part don't overflow 64.
                let at = 44 + 4 * u64::from(parts);
                let at = usize::try_from(at).unwrap_or(usize::MAX);
                if at > b.len() {
                    return Err(format!("it says it has {parts} parts and {n} points, more points than its record holds"));
                }
                if usize::try_from(parts).is_ok_and(|parts| parts > MAX_POINTS) {
                    return Err(format!("it has more than {MAX_POINTS} parts"));
                }
                let pts = self.block(b, at, n, high)?;
                let starts = b.get(44..at).unwrap_or_default().as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c));
                let split = split(&pts, starts)?;
                let left = &mut self.left_out;
                if matches!(kind, 3 | 13 | 23) {
                    Geometry::Lines(split.into_iter().filter_map(|p| line(p.to_vec(), left)).collect())
                } else {
                    Geometry::Polygons(vec![split.into_iter().filter_map(|p| ring(p.to_vec(), left)).collect()])
                }
            }
            other => return Err(format!("{other} isn't a type of shape the format has")),
        };
        if part.points().next().is_some() {
            return Ok(vec![part]);
        }
        if u32_le(b, if matches!(kind, 8 | 18 | 28) { 36 } else { 40 }) == Some(0) {
            count(&mut self.left_out, "a feature with no geometry");
        }
        Ok(Vec::new())
    }

    /// The `n` points at byte `at`, and their heights after the range of them, when `high`.
    fn block(&mut self, b: &[u8], at: usize, n: u32, high: bool) -> Result<Vec<Point>, String> {
        let n = usize::try_from(n).unwrap_or(usize::MAX);
        let heights = at.saturating_add(n.saturating_mul(16)).saturating_add(16);
        let end = if high { heights.saturating_add(n.saturating_mul(8)) } else { heights - 16 };
        if end > b.len() {
            return Err(format!("it says it has {n} points, more points than its record holds"));
        }
        self.positions(b, n, at, high.then_some(heights))
    }

    /// `n` points at byte `at` of `b`, their heights at byte `z`, all known to be there.
    fn positions(&mut self, b: &[u8], n: usize, at: usize, z: Option<usize>) -> Result<Vec<Point>, String> {
        self.points = self.points.saturating_add(n);
        if self.points > MAX_POINTS {
            return Err(format!("the file holds more than {MAX_POINTS} points; clip it to the site in a GIS program first"));
        }
        let number = |at: usize| match f64_le(b, at) {
            x if x.is_nan() => Err("a position isn't a number".to_string()),
            x if x.abs() <= MAX_FILE_COORD => Ok(x),
            _ => Err("a position is past what a drawing holds".to_string()),
        };
        let one = |i: usize| {
            // Below -1e38 is the format's "no data", and some programs write one that isn't a number.
            let z = z.map(|z| z + 8 * i).filter(|z| f64_le(b, *z) >= -1e38);
            Ok(Point { x: number(at + 16 * i)?, y: number(at + 16 * i + 8)?, z: z.map(number).transpose()? })
        };
        (0..n).map(one).collect()
    }
}

/// `pts` in parts, each beginning at one of `starts`: the first at 0, and none before the one it follows.
fn split(pts: &[Point], starts: impl Iterator<Item = u32>) -> Result<Vec<&[Point]>, String> {
    let bad = || format!("a part of it doesn't begin among its {} points, or before the next", pts.len());
    let mut out = Vec::new();
    let mut from = None;
    for start in starts {
        let start = usize::try_from(start).unwrap_or(usize::MAX);
        match from {
            None if start == 0 => {}
            None => return Err(bad()),
            Some(from) => out.push(pts.get(from..start).ok_or_else(bad)?),
        }
        from = Some(start);
    }
    match from {
        Some(from) => out.push(pts.get(from..).ok_or_else(bad)?),
        None if pts.is_empty() => {}
        None => return Err(bad()),
    }
    Ok(out)
}
