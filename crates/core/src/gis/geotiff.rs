//! An elevation raster ([map layers](../../../../docs/areas/gis.md#a-geotiff)): a GeoTIFF, read by the public TIFF 6.0 and BigTIFF
//! descriptions, OGC's GeoTIFF standard (19-008r4) for its place and its map system, and the GDAL project's pages for its two
//! tags, the mark of a cell without a height and the metadata. Its cells go to [`grid`](super::grid), which makes the ground.
//!
//! [`Plan`] reads the file's directories itself and holds every size in them against the caps before the `tiff` crate, which
//! decodes the strips and the tiles, opens the file: only those round the part asked for, one at a time, each given to it as a file of
//! its own ([`Block`]).

use std::collections::{BTreeMap, HashSet};
use std::io::{BufReader, Read, Seek, SeekFrom};

use quick_xml::{XmlVersion, events::BytesStart, events::Event};
use tiff::decoder::{Decoder, DecodingResult, Limits, ifd::Value};
use tiff::tags::Tag;

use super::grid::{Cells, Header, Kept, MAX_CELLS, MAX_FILE, Mark, Part};
use crate::memory::Budget;

/// The most strips or tiles of a raster, and the most cells of all those its ground is read from.
const MAX_BLOCKS: u64 = 1 << 18;
const MAX_READ: u64 = MAX_FILE / 2;
/// The most directories followed, and the most entries of one.
const MAX_DIRECTORIES: usize = 1024;
const MAX_ENTRIES: u64 = 4096;
/// The most geo keys, numbers of theirs, points that place it, and bytes of GDAL's metadata.
const MAX_KEYS: u64 = 1024;
const MAX_NUMBERS: u64 = 4096;
const MAX_POINTS: u64 = 1024;
const MAX_METADATA: u64 = 1 << 20;
/// How far, in cells, a raster may be from square, straight and north up over all of it: programs round what they write.
const SLACK: f64 = 1e-3;
/// A US survey foot, metres.
const SURVEY_FOOT: f64 = 1200.0 / 3937.0;

// TIFF's tags, GeoTIFF's and GDAL's.
const SUBFILE: u16 = 254;
const WIDTH: u16 = 256;
const LENGTH: u16 = 257;
const BITS: u16 = 258;
const COMPRESSION: u16 = 259;
const PHOTOMETRIC: u16 = 262;
const FILL_ORDER: u16 = 266;
const STRIPS: u16 = 273;
const ORIENTATION: u16 = 274;
const SAMPLES: u16 = 277;
const STRIP_ROWS: u16 = 278;
const STRIP_BYTES: u16 = 279;
const PLANAR: u16 = 284;
const PREDICTOR: u16 = 317;
const TILE_WIDTH: u16 = 322;
const TILE_LENGTH: u16 = 323;
const TILES: u16 = 324;
const TILE_BYTES: u16 = 325;
const INSIDE: u16 = 330;
const EXTRA_SAMPLES: u16 = 338;
const FORMAT: u16 = 339;
const SUBSAMPLING: u16 = 530;
const PIXEL_SCALE: u16 = 33_550;
const TIEPOINTS: u16 = 33_922;
const TRANSFORMATION: u16 = 34_264;
const GEO_KEYS: u16 = 34_735;
const GEO_NUMBERS: u16 = 34_736;
const METADATA: u16 = 42_112;
const NO_DATA: u16 = 42_113;

/// Whether a file that begins with `head` is a TIFF, or a BigTIFF: by its first four bytes, whatever it is called.
pub fn is_tiff(head: &[u8]) -> bool {
    [b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"].iter().any(|magic| head.starts_with(*magic))
}

/// The map system a raster's keys give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum System {
    /// The EPSG code they name.
    Named(u32),
    /// They say nothing of it.
    Unsaid,
    /// They say something no code can be told from: why.
    Untold(String),
}

/// An entry of a directory: its type, how many values it has, and the bytes that hold them or where they are.
#[derive(Clone, Copy)]
struct Entry {
    kind: u16,
    count: u64,
    value: [u8; 8],
}

/// How a file's numbers are written.
#[derive(Clone, Copy)]
struct Order {
    little: bool,
    big: bool,
}

impl Order {
    /// `n` as a file of this order has it, in two bytes or in four.
    fn short(self, n: u16) -> [u8; 2] {
        if self.little { n.to_le_bytes() } else { n.to_be_bytes() }
    }

    fn long(self, n: u32) -> [u8; 4] {
        if self.little { n.to_le_bytes() } else { n.to_be_bytes() }
    }

    fn number(self, bytes: &[u8]) -> u64 {
        let push = |n: u64, b: &u8| n << 8 | u64::from(*b);
        if self.little { bytes.iter().rev().fold(0, push) } else { bytes.iter().fold(0, push) }
    }
}

/// One directory: its entries by their tags, and where the next is, 0 for none.
struct Directory {
    order: Order,
    entries: BTreeMap<u16, Entry>,
    next: u64,
}

fn exactly(from: &mut impl Read, n: usize) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0; n];
    from.read_exact(&mut bytes).map_err(|e| match e.kind() {
        std::io::ErrorKind::UnexpectedEof => "it is cut short: it ends inside its directory".to_string(),
        _ => e.to_string(),
    })?;
    Ok(bytes)
}

impl Directory {
    fn read(from: &mut (impl Read + Seek), order: Order, at: u64) -> Result<Directory, String> {
        from.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
        let (count, size, offset) = if order.big { (8, 20, 8) } else { (2, 12, 4) };
        let n = order.number(&exactly(from, count)?);
        if n > MAX_ENTRIES {
            return Err(format!("its directory has {n} entries, more than the {MAX_ENTRIES} one may have"));
        }
        let bytes = exactly(from, n as usize * size)?;
        let entry = |b: &[u8]| {
            let mut value = [0; 8];
            value.iter_mut().zip(b.get(size - offset..)?).for_each(|(v, b)| *v = *b);
            let number = |r: std::ops::Range<usize>| Some(order.number(b.get(r)?));
            Some((number(0..2)? as u16, Entry { kind: number(2..4)? as u16, count: number(4..size - offset)?, value }))
        };
        let entries: Vec<(u16, Entry)> = bytes.chunks_exact(size).filter_map(entry).collect();
        // The decoder passes over one of a type it doesn't know, but in a BigTIFF by too few bytes, and reads the rest wrong.
        if let Some((tag, e)) = entries.iter().find(|(_, e)| order.big && !matches!(e.kind, 1..=13 | 16..=18)) {
            return Err(format!("its tag {tag} is of type {}, which a TIFF doesn't have: save it again in a GIS program", e.kind));
        }
        let entries = entries.into_iter().collect();
        Ok(Directory { order, entries, next: order.number(&exactly(from, offset)?) })
    }

    /// The whole number tag `tag` has, if it is there: one, as its description has it.
    fn whole(&self, tag: u16) -> Result<Option<u64>, String> {
        let Some(e) = self.entries.get(&tag) else { return Ok(None) };
        let size = match e.kind {
            1 => 1,
            3 => 2,
            4 => 4,
            16 if self.order.big => 8,
            _ => 0,
        };
        match e.value.get(..size) {
            Some(bytes) if size > 0 && e.count == 1 => Ok(Some(self.order.number(bytes))),
            _ => Err(format!("its tag {tag} isn't one whole number")),
        }
    }

    /// [`whole`](Self::whole) of a tag it can't do without, `what` it says.
    fn needed(&self, tag: u16, what: &str) -> Result<u64, String> {
        self.whole(tag)?.ok_or_else(|| format!("it doesn't say {what} (tag {tag})"))
    }

    /// An error when tag `tag` has more than `most` values.
    fn within(&self, tag: u16, most: u64) -> Result<(), String> {
        match self.entries.get(&tag) {
            Some(e) if e.count > most => Err(format!("its tag {tag} has {} values, more than the {most} it may have", e.count)),
            _ => Ok(()),
        }
    }
}

/// How a raster's cells lie in its file, checked: everything here is one this reads and within its caps.
struct Plan {
    cols: usize,
    rows: usize,
    /// The cells of a strip or a tile, across and down, and how many of them lie side by side.
    wide: usize,
    tall: usize,
    across: usize,
    tiled: bool,
    /// Whether its numbers are 32-bit floating point.
    float: bool,
    /// The tags that say how its numbers are written, and what they say.
    written: [(u16, u32); 4],
    notes: Vec<String>,
}

/// What compression `n` is called.
fn compression(n: u64) -> String {
    let name = match n {
        2 => "CCITT",
        3 => "CCITT Group 3",
        4 => "CCITT Group 4",
        6 | 7 => "JPEG",
        32_773 => "PackBits",
        34_887 => "LERC",
        34_925 => "LZMA",
        50_000 => "Zstandard",
        50_001 => "WebP",
        50_002 | 52_546 => "JPEG XL",
        _ => return format!("compression {n}"),
    };
    format!("{name} compression")
}

/// Why a raster this doesn't read is refused, and what to do.
fn save_as(has: &str) -> String {
    format!(
        "it has {has}, which isn't read: save it in a GIS program as a GeoTIFF of one band of heights, 32-bit floating point or 16-bit \
         whole numbers, uncompressed or with LZW or Deflate compression"
    )
}

impl Plan {
    /// Reads the directories of `file`: the raster is the first one's, and the others are only looked at for what they are.
    fn read(file: &mut (impl Read + Seek)) -> Result<(Plan, Directory), String> {
        file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let head = exactly(file, 8)?;
        let order = Order { little: head.starts_with(b"II"), big: head.get(2..4).is_some_and(|v| v.contains(&b'+')) };
        let start = if order.big {
            if order.number(head.get(4..8).unwrap_or_default()) != if order.little { 8 } else { 8 << 16 } {
                return Err("it is a BigTIFF whose first bytes aren't one's".into());
            }
            order.number(&exactly(file, 8)?)
        } else {
            order.number(head.get(4..8).unwrap_or_default())
        };
        let first = Directory::read(file, order, start)?;
        let mut plan = Plan::of(&first)?;
        if first.entries.contains_key(&INSIDE) {
            return Err(
                "it holds images inside its raster's own (SubIFDs, tag 330), which aren't read, and one may be a mask of the cells \
                        without a height: save it again in a GIS program, with a NoData value"
                    .into(),
            );
        }

        // The rest of the chain, each once: overviews are left alone, and a mask says which cells have no height.
        let mut seen = HashSet::from([start]);
        let (mut next, mut more) = (first.next, 0);
        while next != 0 {
            if !seen.insert(next) {
                return Err("its directories lead back to one another, so it is damaged: save it again in a GIS program".into());
            }
            if seen.len() > MAX_DIRECTORIES {
                return Err(format!("it holds more than {MAX_DIRECTORIES} images: save the one of the heights alone in a GIS program"));
            }
            // One that can't be read is the end of them: the raster itself was.
            let Ok(d) = Directory::read(file, order, next) else {
                plan.notes.push("a directory after its first can't be read: the file may be cut short".into());
                break;
            };
            let kind = d.whole(SUBFILE).unwrap_or_default().unwrap_or(0);
            if kind & 4 != 0 {
                return Err("it marks the cells without a height by a mask, which isn't read: save it with a NoData value instead (in \
                            GDAL, `-a_nodata`)"
                    .into());
            }
            more += usize::from(kind & 1 == 0);
            next = d.next;
        }
        if more > 0 {
            let s = if more == 1 { "" } else { "s" };
            plan.notes.push(format!("it holds {more} more image{s}: only the first was read"));
        }
        Ok((plan, first))
    }

    fn of(d: &Directory) -> Result<Plan, String> {
        let (cols, rows) = (d.needed(WIDTH, "how many columns it has")?, d.needed(LENGTH, "how many rows it has")?);
        let size = |n: u64| usize::try_from(n).ok().filter(|n| (2..=u32::MAX as usize).contains(n));
        let (Some(cols), Some(rows)) = (size(cols), size(rows)) else {
            return Err(format!("it is {cols} columns by {rows} rows: ground is made from 2 of each up"));
        };
        let kind = d.whole(SUBFILE)?.unwrap_or(0);
        if kind & 5 != 0 {
            return Err(save_as(if kind & 4 != 0 { "a mask first" } else { "a smaller copy of its raster first" }));
        }
        let bands = d.whole(SAMPLES)?.unwrap_or(1);
        if bands != 1 {
            return Err(save_as(&format!("{bands} bands")));
        }
        match d.whole(PHOTOMETRIC)? {
            Some(1) => {}
            Some(0) => return Err(save_as("its numbers the wrong way round (WhiteIsZero)")),
            Some(n) => return Err(save_as(&format!("colours (photometric interpretation {n}), not heights"))),
            None => return Err("it doesn't say what its numbers are (tag 262, PhotometricInterpretation)".into()),
        }
        let (bits, format) = (d.whole(BITS)?.unwrap_or(1), d.whole(FORMAT)?.unwrap_or(1));
        let float = match (bits, format) {
            (16, 1 | 2) => false,
            (32, 3) => true,
            _ => {
                let kind = match format {
                    1 => "whole numbers without a sign",
                    2 => "whole numbers",
                    3 => "floating point numbers",
                    _ => "numbers of no known kind",
                };
                return Err(save_as(&format!("{bits}-bit {kind}")));
            }
        };
        let packed = d.whole(COMPRESSION)?.unwrap_or(1);
        if !matches!(packed, 1 | 5 | 8 | 32_946) {
            return Err(save_as(&compression(packed)));
        }
        let predictor = d.whole(PREDICTOR)?.unwrap_or(1);
        match predictor {
            1 => {}
            // It is a part of the compressions: some programs leave it alone without one, others undo it.
            2 | 3 if packed == 1 => return Err(save_as(&format!("predictor {predictor} on uncompressed numbers"))),
            2 => {}
            3 if float => {}
            n => return Err(save_as(&format!("predictor {n} on its {bits}-bit numbers"))),
        }
        if d.whole(FILL_ORDER)?.unwrap_or(1) != 1 {
            return Err(save_as("the bits of its bytes the other way round (FillOrder 2)"));
        }
        if let n @ (0 | 2..) = d.whole(ORIENTATION)?.unwrap_or(1) {
            return Err(save_as(&format!("its rows turned or mirrored (Orientation {n})")));
        }

        // What the decoder reads as it opens the file, before it can be given limits. One band lies the same way whichever this says.
        d.whole(PLANAR)?;
        for tag in [EXTRA_SAMPLES, SUBSAMPLING] {
            d.within(tag, 16)?;
        }
        let has = |tags: [u16; 2]| tags.map(|t| d.entries.contains_key(&t));
        let tiled = match (has([STRIPS, STRIP_BYTES]), has([TILES, TILE_BYTES])) {
            ([true, true], [false, false]) => false,
            ([false, false], [true, true]) => true,
            _ => return Err("it doesn't say where its strips or its tiles are, and how long".into()),
        };
        let (wide, tall) = if tiled {
            (d.needed(TILE_WIDTH, "how wide its tiles are")?, d.needed(TILE_LENGTH, "how high its tiles are")?)
        } else {
            (cols as u64, d.whole(STRIP_ROWS)?.unwrap_or(rows as u64).min(rows as u64))
        };
        let what = if tiled { "tile" } else { "strip" };
        let one = wide.saturating_mul(tall);
        if one == 0 || one > MAX_CELLS as u64 {
            return Err(format!(
                "it says each of its {what}s is {wide} by {tall} cells, and one may be of 1 to {MAX_CELLS}: save it in smaller tiles in a \
                 GIS program"
            ));
        }
        let across = (cols as u64).div_ceil(wide);
        let blocks = across.saturating_mul((rows as u64).div_ceil(tall));
        if blocks > MAX_BLOCKS {
            return Err(format!(
                "it says {cols} columns by {rows} rows, in {blocks} {what}s: more than the {MAX_BLOCKS} one may have. Save it in tiles of \
                 512 by 512 cells in a GIS program, or only the site's part of it"
            ));
        }
        for tag in if tiled { [TILES, TILE_BYTES] } else { [STRIPS, STRIP_BYTES] } {
            let n = d.entries.get(&tag).map_or(0, |e| e.count);
            if n != blocks {
                return Err(format!("it says {cols} columns by {rows} rows, which is {blocks} {what}s, and lists {n}: it is damaged"));
            }
        }
        let [wide, tall, across] = [wide, tall, across].map(|n| n as usize);
        let written = [(BITS, bits), (COMPRESSION, packed), (PREDICTOR, predictor), (FORMAT, format)].map(|(tag, n)| (tag, n as u32));
        Ok(Plan { cols, rows, wide, tall, across, tiled, float, written, notes: Vec::new() })
    }

    /// Which strips or tiles hold cells of `rows` and `cols`, counted from the north and the west, in the file's order.
    fn blocks(&self, rows: &std::ops::Range<usize>, cols: &std::ops::Range<usize>) -> impl Iterator<Item = (usize, usize)> + use<> {
        let of = |r: &std::ops::Range<usize>, n: usize| r.start / n..r.end.div_ceil(n);
        let across = of(cols, self.wide);
        of(rows, self.tall).flat_map(move |j| across.clone().map(move |i| (j, i)))
    }
}

/// One strip or tile as a file of its own: a directory of what [`Plan`] checked and nothing else, then its bytes where they are. So the
/// decoder goes by no size but those, reads no further than its end, and gives a tile whole, with what of it is past the last column:
/// trimming that itself, a row at a time, it takes the end of some LZW tiles for damage.
#[derive(Debug)]
struct Block<'a, R> {
    head: Vec<u8>,
    file: &'a mut BufReader<R>,
    /// Where its bytes are in `file`, and how many there are.
    start: u64,
    long: u64,
    at: u64,
}

impl<'a, R: Read + Seek> Block<'a, R> {
    /// The one of `rows` rows whose bytes are `long` from `start` on.
    fn new(file: &'a mut BufReader<R>, order: Order, plan: &Plan, rows: usize, (start, long): (u64, u64)) -> Block<'a, R> {
        let mut tags = BTreeMap::from(plan.written);
        let ends = 8 + 2 + 12 * (tags.len() as u32 + 7) + 4;
        tags.extend([(WIDTH, plan.wide as u32), (LENGTH, rows as u32), (STRIP_ROWS, rows as u32), (PHOTOMETRIC, 1), (SAMPLES, 1)]);
        // No more than the bytes read at all may be, which a `u32` holds.
        tags.extend([(STRIPS, ends), (STRIP_BYTES, u32::try_from(long).unwrap_or(u32::MAX))]);
        let mut head = if order.little { b"II".to_vec() } else { b"MM".to_vec() };
        head.extend(order.short(42));
        head.extend(order.long(8));
        head.extend(order.short(tags.len() as u16));
        for (tag, n) in tags {
            // Each is one whole number of four bytes.
            head.extend([order.short(tag), order.short(4)].concat());
            head.extend([order.long(1), order.long(n)].concat());
        }
        head.extend(order.long(0));
        Block { head, file, start, long, at: 0 }
    }
}

impl<R: Read + Seek> Read for Block<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let head = usize::try_from(self.at).ok().and_then(|at| self.head.get(at..)).filter(|rest| !rest.is_empty());
        let n = if let Some(mut head) = head {
            head.read(buf)?
        } else {
            let left = (self.head.len() as u64 + self.long).saturating_sub(self.at);
            let left = usize::try_from(left).unwrap_or(usize::MAX).min(buf.len());
            self.file.read(buf.get_mut(..left).unwrap_or_default())?
        };
        self.at += n as u64;
        Ok(n)
    }
}

impl<R: Read + Seek> Seek for Block<'_, R> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
            SeekFrom::End(by) => (self.head.len() as u64 + self.long).checked_add_signed(by),
        };
        let at = at.ok_or(std::io::ErrorKind::InvalidInput)?;
        self.file.seek(SeekFrom::Start(self.start.saturating_add(at.saturating_sub(self.head.len() as u64))))?;
        self.at = at;
        Ok(at)
    }
}

/// How much the decoder may hold.
fn limits() -> Limits {
    let mut limits = Limits::unlimited();
    limits.decoding_buffer_size = MAX_CELLS * 4;
    limits.ifd_value_size = MAX_BLOCKS as usize * 8;
    limits.intermediate_buffer_size = MAX_FILE as usize;
    limits
}

/// A raster being read: what it says of itself, and then its cells.
pub struct Reader<R: Read + Seek> {
    decoder: Decoder<BufReader<R>>,
    order: Order,
    plan: Plan,
    header: Header,
    pub system: System,
    /// Metres to the unit of its grid by its keys, when they say one: that of the system it is in, whoever names that.
    pub grid_unit: Option<f64>,
    /// Metres to the unit of its heights, when it says one.
    pub unit: Option<f64>,
    /// What a number of it is multiplied by, and what is then added, to be a height in metres.
    metres: [f64; 2],
}

impl<R: Read + Seek> Reader<R> {
    /// What `file` says of itself, whole and checked; no cell of it is read.
    pub fn open(file: R) -> Result<Reader<R>, String> {
        let mut file = BufReader::new(file);
        let (mut plan, directory) = Plan::read(&mut file)?;
        file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let decoder = Decoder::new(file).map_err(damaged)?.with_limits(limits());
        let order = directory.order;
        let mut tags = Tags { decoder, directory };

        let keys = Keys::read(&mut tags)?;
        let (system, grid_unit) = keys.system()?;
        let place = Place::read(&mut tags, &plan, keys.points)?;
        let Heights { metres, unit, scaled, notes } = heights(&mut tags, &keys)?;
        plan.notes.extend(notes);
        let no_data = match tags.text(NO_DATA, 64)? {
            Some(t) if !t.trim().is_empty() => {
                let mark = t.trim().parse::<f64>().map_err(|_| format!("its NoData value isn't a number: {}", super::clean(&t, 24)))?;
                // As one of its cells would have it: a float has fewer digits than the text.
                Mark::Exact(if plan.float { f64::from(mark as f32) } else { mark })
            }
            // The habit of files that don't say is a height no ground has, which a number to be scaled isn't.
            _ if scaled => Mark::Nothing,
            _ => Mark::Unsaid,
        };
        let header = Header { cols: plan.cols, rows: plan.rows, x: place.x, y: place.y, cell: place.cell, no_data };
        Ok(Reader { decoder: tags.decoder, order, plan, header, system, grid_unit, unit, metres })
    }

    pub fn header(&self) -> Header {
        self.header
    }

    /// What there is to say of it, for the reply.
    pub fn notes(&self) -> &[String] {
        &self.plan.notes
    }

    /// Whether its heights are its numbers as they are, neither scaled nor turned from another unit.
    pub fn plain(&self) -> bool {
        self.metres == [1.0, 0.0]
    }

    /// The cells of one strip or tile, which are held while they are read.
    pub fn block(&self) -> usize {
        self.plan.wide * self.plan.tall
    }

    /// The heights of `part`, read from the strips or the tiles it lies on, and what to note of those.
    pub fn cells(mut self, part: Part, budget: &Budget) -> Result<(Cells, Option<String>), String> {
        let Plan { wide, tall, across, tiled, .. } = self.plan;
        let north = self.header.rows.saturating_sub(part.row + part.rows);
        let (rows, columns) = (north..north + part.rows, part.col..part.col + part.cols);
        let mut table = |tag: u16| {
            self.decoder.get_tag_u64_vec(Tag::from_u16_exhaustive(tag)).map_err(|e| format!("its tag {tag} can't be read ({e})"))
        };
        let [places, lengths] = if tiled { [TILES, TILE_BYTES] } else { [STRIPS, STRIP_BYTES] };
        let (places, lengths) = (table(places)?, table(lengths)?);
        let what = if tiled { "tile" } else { "strip" };
        // Where one is and how long: none for one the file leaves out, whose every number is its NoData value, or 0 without one.
        let find = |n: usize| {
            let half = |has: &str| Err(format!("its {what} {} of {} is damaged: the file says {has}", n + 1, places.len()));
            match (places.get(n).copied().unwrap_or(0), lengths.get(n).copied().unwrap_or(0)) {
                (0, 0) => Ok(None),
                (0, _) => half("how long it is but not where"),
                (_, 0) => half("where it is but not how long"),
                at => Ok(Some(at)),
            }
        };

        let (mut read, mut bytes, mut out, mut all) = (0u64, 0u64, 0, 0);
        for (j, i) in self.plan.blocks(&rows, &columns) {
            all += 1;
            let Some((_, long)) = find(j * across + i)? else {
                out += 1;
                continue;
            };
            read += (wide * tall) as u64;
            bytes = bytes.saturating_add(long);
        }
        if read > MAX_READ || bytes > MAX_FILE {
            return Err(format!(
                "its ground would be read from {read} cells in {bytes} bytes of the file, and at most {MAX_READ} in {MAX_FILE} are read: \
                 give a smaller `boundary`, or save it in tiles in a GIS program"
            ));
        }
        let zeros = !matches!(self.header.no_data, Mark::Exact(_));
        let mut kept = Kept::new(&self.header, part, self.metres, |mark| {
            format!("When it marks a cell without one, the file says so: give it the NoData value {mark} in a GIS program")
        });
        for (j, i) in self.plan.blocks(&rows, &columns) {
            budget.check()?;
            let n = j * across + i;
            let Some(at) = find(n)? else {
                if zeros {
                    let within = |r: &std::ops::Range<usize>, k: usize, n: usize| r.start.max(k * n)..r.end.min((k + 1) * n);
                    for r in within(&rows, j, tall) {
                        within(&columns, i, wide).try_for_each(|c| kept.take((r, c), 0.0, || "0".into()))?;
                    }
                }
                continue;
            };
            let failed = |e: String| format!("its {what} {} of {} can't be read, so it is cut short or damaged ({e})", n + 1, places.len());
            // The last ones are read as far as the raster's last row.
            let height = tall.min(self.header.rows - j * tall);
            let block = Block::new(self.decoder.inner(), self.order, &self.plan, height, at);
            let block = Decoder::new(block).and_then(|d| d.with_limits(limits()).read_chunk(0)).map_err(|e| failed(e.to_string()))?;
            // What is past the raster's last column is past those asked for too.
            let mut take = |at: usize, v: f64| {
                let (r, c) = (j * tall + at / wide, i * wide + at % wide);
                if rows.contains(&r) && columns.contains(&c) { kept.take((r, c), v, || format!("{v:?}")) } else { Ok(()) }
            };
            match block {
                DecodingResult::F32(z) => z.iter().enumerate().try_for_each(|(at, z)| take(at, f64::from(*z))),
                DecodingResult::I16(z) => z.iter().enumerate().try_for_each(|(at, z)| take(at, f64::from(*z))),
                DecodingResult::U16(z) => z.iter().enumerate().try_for_each(|(at, z)| take(at, f64::from(*z))),
                _ => Err(failed("other numbers than it says".into())),
            }?;
        }
        let are = if zeros {
            let z = self.metres[1];
            format!("with no NoData value their cells are 0 in it, {z} m high. If they have no height, give it a NoData value")
        } else {
            "their cells have no height".into()
        };
        let note = (out > 0).then(|| format!("the file leaves out {out} of the {all} {what}s its ground is read from: {are}"));
        Ok((kept.done(), note))
    }
}

fn damaged(e: tiff::TiffError) -> String {
    format!("it can't be read, so it is damaged or of a kind this doesn't know ({})", super::clean(&e.to_string(), 200))
}

/// The tags of the raster's directory, read by the decoder once their sizes are checked.
struct Tags<R: Read + Seek> {
    decoder: Decoder<BufReader<R>>,
    directory: Directory,
}

impl<R: Read + Seek> Tags<R> {
    fn value(&mut self, tag: u16, most: u64) -> Result<Option<Value>, String> {
        self.directory.within(tag, most)?;
        self.decoder.find_tag(Tag::from_u16_exhaustive(tag)).map_err(|e| unreadable(tag, &e))
    }

    fn numbers(&mut self, tag: u16, most: u64) -> Result<Option<Vec<f64>>, String> {
        self.value(tag, most)?.map(|v| v.into_f64_vec().map_err(|e| unreadable(tag, &e))).transpose()
    }

    fn text(&mut self, tag: u16, most: u64) -> Result<Option<String>, String> {
        self.value(tag, most)?.map(|v| v.into_string().map_err(|e| unreadable(tag, &e))).transpose()
    }
}

fn unreadable(tag: u16, e: &tiff::TiffError) -> String {
    format!("its tag {tag} can't be read ({})", super::clean(&e.to_string(), 200))
}

/// Metres to unit `code` of EPSG's: the metre and the two feet maps are made in.
fn unit(code: u16) -> Option<f64> {
    match code {
        9001 => Some(1.0),
        9002 => Some(0.3048),
        9003 => Some(SURVEY_FOOT),
        _ => None,
    }
}

/// The GeoTIFF keys this goes by.
struct Keys {
    said: BTreeMap<u16, Key>,
    /// Whether a height stands at the corner numbers count from, and not in the middle of a cell (`PixelIsPoint`).
    points: bool,
}

#[derive(Clone, Copy)]
enum Key {
    Code(u16),
    Number(f64),
    Other,
}

const MODEL: u16 = 1024;
const RASTER: u16 = 1025;
const GEOGRAPHIC: u16 = 2048;
const PROJECTED: u16 = 3072;
const GRID_UNIT: u16 = 3076;
const GRID_UNIT_SIZE: u16 = 3077;
const VERTICAL: u16 = 4096;
const VERTICAL_UNIT: u16 = 4099;
/// What a key says of a thing the file describes itself, without a code.
const OWN: u16 = 32_767;

impl Keys {
    fn read<R: Read + Seek>(tags: &mut Tags<R>) -> Result<Keys, String> {
        let directory = tags.value(GEO_KEYS, 4 + 4 * MAX_KEYS)?.map(Value::into_u16_vec).transpose();
        let directory = directory.map_err(|e| unreadable(GEO_KEYS, &e))?.unwrap_or_default();
        let numbers = tags.numbers(GEO_NUMBERS, MAX_NUMBERS)?.unwrap_or_default();
        let mut said = BTreeMap::new();
        if let Some((head, keys)) = directory.split_first_chunk::<4>() {
            if head[0] != 1 || keys.len() < 4 * usize::from(head[3]) {
                return Err("its geo keys are damaged (tag 34735)".into());
            }
            for [id, place, count, value] in keys.as_chunks::<4>().0.iter().take(usize::from(head[3])) {
                let key = match (*place, *count) {
                    (0, _) => Key::Code(*value),
                    (GEO_KEYS, 1) => Key::Code(*directory.get(usize::from(*value)).ok_or("a geo key's code is missing (tag 34735)")?),
                    (GEO_NUMBERS, 1) => Key::Number(*numbers.get(usize::from(*value)).ok_or("a geo key's number is missing (tag 34736)")?),
                    _ => Key::Other,
                };
                if [MODEL, RASTER, GEOGRAPHIC, PROJECTED, GRID_UNIT, VERTICAL, VERTICAL_UNIT].contains(id) && !matches!(key, Key::Code(_)) {
                    return Err(format!("its geo key {id} isn't a code"));
                }
                if said.insert(*id, key).is_some() {
                    return Err(format!("its geo key {id} is there twice"));
                }
            }
        } else if !directory.is_empty() {
            return Err("its geo keys are damaged (tag 34735)".into());
        }
        let mut keys = Keys { said, points: false };
        keys.points = match keys.code(RASTER) {
            None | Some(0 | 1) => false,
            Some(2) => true,
            Some(n) => return Err(format!("it doesn't say whether a height is a cell's or a point's: its raster type is {n}")),
        };
        Ok(keys)
    }

    fn code(&self, key: u16) -> Option<u16> {
        self.said.get(&key).and_then(|k| if let Key::Code(n) = k { Some(*n) } else { None })
    }

    /// The map system, and metres to the unit of its grid when the keys say one.
    fn system(&self) -> Result<(System, Option<f64>), String> {
        let (model, projected, geographic) = (self.code(MODEL), self.code(PROJECTED), self.code(GEOGRAPHIC));
        let grid_unit = match self.code(GRID_UNIT) {
            None | Some(0) => None,
            Some(OWN) => match self.said.get(&GRID_UNIT_SIZE) {
                Some(Key::Number(n)) => Some(*n),
                _ => return Err("its map system counts in a unit of its own it doesn't give the size of".into()),
            },
            Some(n) => Some(unit(n).ok_or_else(|| format!("its map system counts in EPSG's unit {n}, which this version doesn't know"))?),
        };
        let to_ours = "save it in the project's map system in a GIS program";
        let degrees = || format!("it is in longitude and latitude, of a system it gives no EPSG code for, and isn't converted: {to_ours}");
        let system = match (model, projected, geographic) {
            (Some(3), ..) => return Err(format!("it is in geocentric coordinates, which are no map's: {to_ours}")),
            (Some(2), _, Some(code @ 1024..OWN)) | (None | Some(0), None, Some(code @ 1024..OWN)) => System::Named(code.into()),
            (Some(2), ..) | (None | Some(0), None, Some(_)) => return Err(degrees()),
            (_, Some(code @ 1024..OWN), _) => System::Named(code.into()),
            (None | Some(0), None, None) => System::Unsaid,
            _ => System::Untold("it describes a map system of its own, without an EPSG code".into()),
        };
        Ok((system, grid_unit))
    }
}

/// Where the middle of a raster's lower left cell is on the map, and how wide a cell is.
struct Place {
    x: f64,
    y: f64,
    cell: f64,
}

impl Place {
    fn read<R: Read + Seek>(tags: &mut Tags<R>, plan: &Plan, points: bool) -> Result<Place, String> {
        let scale = tags.numbers(PIXEL_SCALE, 3)?;
        let ties = tags.numbers(TIEPOINTS, 6 * MAX_POINTS)?;
        let matrix = tags.numbers(TRANSFORMATION, 16)?;
        let (cols, rows) = (plan.cols as f64, plan.rows as f64);
        let turned =
            "it is turned or sheared on the map, and only a raster with north up is read: resample it with north up in a GIS program";
        let lifted = "its place on the map lifts or scales its heights too, which isn't read: save it again in a GIS program";
        // What is at the raster's own zero, and the cell's sides east and south.
        let (x, y, wide, tall) = match (scale.as_deref(), ties.as_deref(), matrix.as_deref()) {
            (Some(_), _, Some(_)) => {
                return Err("it says where it lies twice, by a scale and by a transformation: save it again in a GIS program".into());
            }
            (Some(&[wide, tall, up]), Some(ties), None) if ties.len() >= 6 && ties.len().is_multiple_of(6) => {
                let mut at = ties.as_chunks::<6>().0.iter().map(|[i, j, k, x, y, z]| (x - i * wide, y + j * tall, *k == 0.0 && *z == 0.0));
                let Some((x, y, flat)) = at.next() else { return Err("it isn't placed on the map".into()) };
                if !flat || !(up == 0.0 || up == 1.0) {
                    return Err(lifted.into());
                }
                // Written so that a number that isn't one is off.
                let near = |a: f64, b: f64| (a - b).abs() <= SLACK * wide.abs();
                if !at.all(|(a, b, flat)| flat && near(a, x) && near(b, y)) {
                    return Err("it is placed by points that don't agree with its scale: resample it with north up in a GIS program".into());
                }
                (x, y, wide, tall)
            }
            (None, _, Some(&[a, b, _, x, d, e, _, y, g, h, up, z, 0.0, 0.0, 0.0, 1.0])) => {
                if !(b.abs() * rows <= SLACK * a.abs() && d.abs() * cols <= SLACK * e.abs()) {
                    return Err(turned.into());
                }
                if !([g, h, z] == [0.0; 3] && (up == 0.0 || up == 1.0)) {
                    return Err(lifted.into());
                }
                (x, y, a, -e)
            }
            (None, Some(_), None) => {
                return Err(
                    "it is placed by control points only, without a cell size: georeference it with north up in a GIS program".into()
                );
            }
            (None, None, None) => {
                return Err(
                    "it doesn't say where it lies on the map: a plain TIFF, even with a .tfw beside it, isn't placed. Save it as a \
                            GeoTIFF in a GIS program"
                        .into(),
                );
            }
            _ => return Err("its place on the map is damaged (tags 33550, 33922 and 34264)".into()),
        };
        let on_map = |v: f64| crate::coordinates::on_map(v * 1000.0);
        if ![x, y, wide, tall].into_iter().all(on_map) {
            return Err(format!("its place is on no map: {x}, {y}, with cells of {wide} by {tall}"));
        }
        if wide <= 0.0 || tall <= 0.0 {
            return Err(format!(
                "its cells are {wide} by {tall}, so its rows or columns run the wrong way: save it with north up in a GIS program"
            ));
        }
        if (wide - tall).abs() * cols.max(rows) > SLACK * wide {
            return Err(format!("its cells are {wide} by {tall}, not square: resample it to square ones in a GIS program"));
        }
        // A cell's own zero is its north west corner, or its middle when it is a point.
        let half = if points { 0.0 } else { 0.5 };
        Ok(Place { x: x + half * wide, y: y - (rows - 1.0 + half) * tall, cell: wide })
    }
}

/// What GDAL's metadata says of the raster's numbers: what they are multiplied by, what is then added, and the unit that gives.
fn metadata<R: Read + Seek>(tags: &mut Tags<R>) -> Result<(f64, f64, Option<String>), String> {
    let (mut scale, mut offset, mut unit) = (1.0, 0.0, None);
    let xml = tags.text(METADATA, MAX_METADATA)?.unwrap_or_default();
    let items = items(xml.trim())
        .map_err(|_| "its GDAL metadata, which may scale its heights, can't be read (tag 42112): save it again in a GIS program")?;
    for (role, value) in items {
        let value = value.trim();
        let number = || {
            let v = value.parse::<f64>().ok().filter(|v| v.is_finite());
            v.ok_or_else(|| format!("its GDAL metadata scales its heights by what is no number: {}", super::clean(value, 24)))
        };
        match role.as_str() {
            "scale" => scale = number()?,
            "offset" => offset = number()?,
            "unittype" if !value.is_empty() => unit = Some(super::clean(value, 40)),
            _ => {}
        }
    }
    if scale == 0.0 {
        return Err("its GDAL metadata scales its heights by 0: save it again in a GIS program".into());
    }
    Ok((scale, offset, unit))
}

/// The items of GDAL's metadata `xml` that have a role and are of the first band or of all: the role, and the text. It is read from one end
/// to the other and no tree is made of it: names and attributes held against one another could take minutes.
fn items(xml: &str) -> Result<Vec<(String, String)>, String> {
    let wrong = |e: &dyn std::fmt::Display| e.to_string();
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut items = Vec::new();
    // How deep it is, and the item it is in: how deep that one is, its role and its text.
    let (mut depth, mut item) = (0usize, None::<(usize, String, String)>);
    loop {
        let event = reader.read_event().map_err(|e| wrong(&e))?;
        let own = item.as_mut().filter(|i| i.0 == depth).map(|i| &mut i.2);
        match (event, own) {
            (Event::Start(e), _) => {
                depth += 1;
                if item.is_none() {
                    item = role(&e)?.map(|role| (depth, role, String::new()));
                }
            }
            (Event::Empty(e), None) => {
                if item.is_none() {
                    items.extend(role(&e)?.map(|role| (role, String::new())));
                }
            }
            (Event::Text(e), Some(text)) => text.push_str(&e.xml_content(XmlVersion::Implicit1_0).map_err(|e| wrong(&e))?),
            (Event::CData(e), Some(text)) => text.push_str(&e.decode().map_err(|e| wrong(&e))?),
            (Event::GeneralRef(e), Some(text)) => {
                let name = e.decode().map_err(|e| wrong(&e))?;
                text.push_str(&quick_xml::escape::unescape(&format!("&{name};")).map_err(|e| wrong(&e))?);
            }
            (Event::End(_), _) => {
                items.extend(item.take_if(|i| i.0 == depth).map(|(_, role, text)| (role, text)));
                depth = depth.saturating_sub(1);
            }
            (Event::DocType(_), _) => return Err("it has a document type".into()),
            (Event::Eof, _) => return if depth == 0 { Ok(items) } else { Err("it is cut short".into()) },
            _ => {}
        }
    }
}

/// The role of element `e`, when it is an item of the first band or of all.
fn role(e: &BytesStart) -> Result<Option<String>, String> {
    if e.name().as_ref() != b"Item" {
        return Ok(None);
    }
    let (mut role, mut first) = (None, true);
    let mut attributes = e.attributes();
    // Whether one is there twice is asked of each against all before it.
    attributes.with_checks(false);
    for a in attributes {
        let a = a.map_err(|e| e.to_string())?;
        let value = || a.normalized_value(XmlVersion::Implicit1_0).map_err(|e| e.to_string());
        match a.key.as_ref() {
            b"role" => role = Some(value()?.into_owned()),
            b"sample" => first = value()?.trim() == "0",
            _ => {}
        }
    }
    Ok(role.filter(|_| first))
}

/// The units `text` may mean, metres to each: a foot that doesn't say which is either, and a word not known here is none.
fn named(text: &str) -> &'static [f64] {
    let word: String = text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    match word.as_str() {
        "m" | "metre" | "metres" | "meter" | "meters" => &[1.0],
        "ft" | "foot" | "feet" => &[0.3048, SURVEY_FOOT],
        "internationalfoot" | "internationalfeet" | "footinternational" => &[0.3048],
        "ussurveyfoot" | "ussurveyfeet" | "surveyfoot" | "surveyfeet" | "usfoot" | "usfeet" | "footus" | "ftus" | "usft" => &[SURVEY_FOOT],
        _ => &[],
    }
}

/// How a raster's numbers are heights: what they are multiplied by and what is then added to be metres, metres to their unit when it
/// says one, and what to note of it.
struct Heights {
    metres: [f64; 2],
    unit: Option<f64>,
    /// Whether the file scales its numbers or adds to them, its unit apart.
    scaled: bool,
    notes: Vec<String>,
}

fn heights<R: Read + Seek>(tags: &mut Tags<R>, keys: &Keys) -> Result<Heights, String> {
    let (scale, offset, text) = metadata(tags)?;
    let key = match keys.code(VERTICAL_UNIT) {
        None | Some(0) => None,
        Some(n) => {
            let known = unit(n)
                .ok_or_else(|| format!("its heights are in EPSG's unit {n}, which this doesn't know: save it with heights in metres"))?;
            Some(known)
        }
    };
    let vertical = keys.code(VERTICAL);
    // The systems of heights EPSG has that are in feet themselves; any other's unit isn't known here.
    let feet = match vertical {
        Some(5702 | 6360) => Some(SURVEY_FOOT),
        Some(8228) => Some(0.3048),
        _ => None,
    };
    let says = match (key, feet, vertical) {
        (None, Some(_), Some(code)) => format!("its system of heights, EPSG:{code}, has them"),
        _ => "its geo keys say".into(),
    };
    let unit = match (key.or(feet), text.as_deref()) {
        (Some(unit), Some(t)) if !named(t).contains(&unit) => {
            return Err(format!(
                "its geo keys and its GDAL metadata (`{t}`) give its heights in different units: save it with heights in metres"
            ));
        }
        (Some(unit), _) => Some(unit),
        (None, Some(t)) if named(t) == [1.0] => Some(1.0),
        // A foot is two: the text alone doesn't say which.
        (None, Some(t)) => return Err(format!("its heights are in `{t}`, by its GDAL metadata: save it with heights in metres")),
        (None, None) => None,
    };
    let mut notes = Vec::new();
    let scaled = [scale, offset] != [1.0, 0.0];
    if scaled {
        notes.push(format!("its heights are its numbers times {scale} plus {offset}, as its GDAL metadata says"));
    }
    match (unit, vertical) {
        (Some(unit), _) if unit != 1.0 => {
            let feet = if unit == SURVEY_FOOT { "US survey feet" } else { "feet" };
            notes.push(format!("its heights are in {feet}, as {says}, and were turned to metres"));
        }
        (None, Some(code @ 1024..OWN)) => {
            notes.push(format!("its heights are read as metres: check that EPSG:{code} is in metres, since the file doesn't say"));
        }
        _ => {}
    }
    let by = unit.unwrap_or(1.0);
    Ok(Heights { metres: [scale * by, offset * by], unit, scaled, notes })
}
