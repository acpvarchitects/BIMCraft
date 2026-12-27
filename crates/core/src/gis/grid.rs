//! An elevation grid ([map layers](../../../../docs/areas/gis.md#an-elevation-grid)): an ESRI ASCII grid, read by the public
//! description of the format (ArcGIS's "Esri ASCII raster format"), and the ground its cells make, or those of a
//! [`geotiff`](super::geotiff). A height stands at the middle of its cell, so the ground runs between cells that have one: where
//! four together do. A cell with none is a hole in it.
//!
//! The text is read a word at a time, and only the cells of the part asked for are kept, so a file of any size takes no more
//! memory than its part does.

use std::collections::{BTreeMap, HashMap};
use std::io::Read;

use crate::geom::{self, Faces, P2};
use crate::memory::Budget;
use crate::model::{Georeference, MAX_TOPO_POINTS, TOL};
use crate::site::import::drop_straight;
use crate::triangulation::MAX_CORNERS;

/// The most bytes of a grid read, and the most of its cells kept at once.
pub const MAX_FILE: u64 = 256 << 20;
pub const MAX_CELLS: usize = 16_000_000;
/// The height past which a number is no ground's, metres up or down: a mark for a cell without one that the header doesn't give.
const MAX_HEIGHT: f64 = 9_000.0;
/// What marks a cell without a height when the header doesn't say, by the format's description.
const NO_DATA: f64 = -9999.0;
/// The cells a ground is made from, mm across.
const CELL: std::ops::RangeInclusive<f64> = 10.0..=1e7;
/// The most edges of its outline and its holes: past them they are drawn to more than a cell.
const MAX_EDGES: usize = 4_000;
/// The most times blocks are taken away from where a boundary meets a hole at a point: each time parts all there are.
const MAX_PARTINGS: usize = 64;
/// The longest word a number is written with.
const MAX_WORD: usize = 64;
/// The header's keys. `dx` and `dy` are other programs', for cells that aren't square.
const KEYS: [&str; 11] =
    ["ncols", "nrows", "xllcorner", "xllcenter", "yllcorner", "yllcenter", "cellsize", "nodata_value", "nodata", "dx", "dy"];

/// Whether a file that begins with `head` is a grid: by its first word, since points files are named .asc too.
pub fn is_grid(head: &[u8]) -> bool {
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head).trim_ascii_start();
    let word = head.split(u8::is_ascii_whitespace).next().unwrap_or_default();
    KEYS.iter().any(|k| word.eq_ignore_ascii_case(k.as_bytes()))
}

/// The number that marks a cell without a height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// The file doesn't say: the format's own.
    Unsaid,
    /// As the header writes it, with fewer digits than its cells at times.
    Written(f64),
    /// To the last digit, as a cell holds it.
    Exact(f64),
    /// No number: every one is a height, the format's own mark too, which is told.
    Nothing,
}

/// What a grid's header says: how many cells, where the middle of its lower left one is and how wide each is, in its map
/// system's unit, and the number that marks a cell without a height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Header {
    pub cols: usize,
    pub rows: usize,
    pub x: f64,
    pub y: f64,
    pub cell: f64,
    pub no_data: Mark,
}

impl Header {
    /// Whether height `v` marks a cell without one. One no ground has is written with fewer digits than the header's at times.
    fn missing(&self, v: f64) -> bool {
        let (mark, exact) = match self.no_data {
            Mark::Unsaid => (NO_DATA, false),
            Mark::Written(mark) => (mark, false),
            Mark::Exact(mark) => (mark, true),
            Mark::Nothing => return false,
        };
        let near = || !exact && mark.is_finite() && mark.abs() > MAX_HEIGHT && (v - mark).abs() <= mark.abs() * 1e-6;
        v == mark || (mark.is_nan() && v.is_nan()) || near()
    }
}

/// A grid being read: its words, and the first of its heights once its header is.
pub struct Reader<R> {
    from: R,
    buffer: Vec<u8>,
    at: usize,
    read: u64,
    word: Vec<u8>,
    /// Whether `word` is one not taken yet.
    held: bool,
}

/// `word` for a message.
fn shown(word: &[u8]) -> String {
    super::clean(&String::from_utf8_lossy(word), 24)
}

fn number(word: &[u8]) -> Option<f64> {
    std::str::from_utf8(word).ok().filter(|w| w.len() <= MAX_WORD)?.parse().ok()
}

impl<R: Read> Reader<R> {
    pub fn new(from: R) -> Reader<R> {
        Reader { from, buffer: Vec::new(), at: 0, read: 0, word: Vec::new(), held: false }
    }

    /// Reads the next word, no more of it than says it is too long; false at the end.
    fn next(&mut self) -> Result<bool, String> {
        if std::mem::take(&mut self.held) {
            return Ok(true);
        }
        self.word.clear();
        loop {
            let Some(&b) = self.buffer.get(self.at) else {
                self.buffer.resize(1 << 16, 0);
                let n = loop {
                    match self.from.read(&mut self.buffer) {
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                        n => break n.map_err(|e| e.to_string())?,
                    }
                };
                self.buffer.truncate(n);
                self.at = 0;
                self.read += n as u64;
                if self.read > MAX_FILE {
                    return Err(format!("it is more than the {MAX_FILE} bytes a grid may be; clip it to the site in a GIS program first"));
                }
                if n == 0 {
                    return Ok(!self.word.is_empty());
                }
                continue;
            };
            self.at += 1;
            if b.is_ascii_whitespace() {
                if !self.word.is_empty() {
                    return Ok(true);
                }
            } else if self.word.len() <= MAX_WORD {
                self.word.push(b);
            }
        }
    }

    /// The grid's header, its keys in any order and case; the word after it is its first height.
    pub fn header(&mut self) -> Result<Header, String> {
        let mut said: HashMap<&'static str, String> = HashMap::new();
        while self.next()? {
            let word = self.word.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&self.word);
            let Some(key) = KEYS.into_iter().find(|k| word.eq_ignore_ascii_case(k.as_bytes())) else {
                self.held = true;
                break;
            };
            if matches!(key, "dx" | "dy") {
                return Err(format!("its header has `{key}`, for cells that aren't square: resample it to square ones in a GIS program"));
            }
            if !self.next()? {
                return Err(format!("its header has no number after `{key}`"));
            }
            let key = if key == "nodata" { "nodata_value" } else { key };
            // Whole, or not at all: a number cut short is another number.
            if self.word.len() > MAX_WORD {
                return Err(format!("its `{key}` is longer than the {MAX_WORD} characters a number may take: {}", shown(&self.word)));
            }
            if !self.word.iter().all(u8::is_ascii_graphic) {
                return Err(format!("its `{key}` isn't a number: {}", shown(&self.word)));
            }
            if said.insert(key, super::clean(&String::from_utf8_lossy(&self.word), MAX_WORD)).is_some() {
                return Err(format!("its header has `{key}` twice"));
            }
        }
        let missing = |what: &str| format!("its header has no {what}");
        let count = |key: &str| {
            let text = said.get(key).ok_or_else(|| missing(&format!("`{key}`")))?;
            let n = text.parse::<usize>().ok().filter(|n| *n > 1);
            n.ok_or_else(|| format!("its `{key}` is a whole number from 2 up, not {text}"))
        };
        let (cols, rows) = (count("ncols")?, count("nrows")?);
        // Each cell is a character and a space at least.
        if cols.checked_mul(rows).is_none_or(|n| n as u64 > MAX_FILE / 2) {
            return Err(format!("its header says {cols} columns by {rows} rows: more cells than a grid of {MAX_FILE} bytes holds"));
        }
        let real = |key: &str, text: &str| {
            let v = text.parse::<f64>().ok().filter(|v| crate::coordinates::on_map(v * 1000.0));
            v.ok_or_else(|| format!("its `{key}` is no number on a map: {text}"))
        };
        let text = said.get("cellsize").ok_or_else(|| missing("`cellsize`"))?;
        let cell = real("cellsize", text)?;
        if cell <= 0.0 {
            return Err(format!("its `cellsize` is a length above 0, not {text}"));
        }
        // A corner is half a cell out from the middle of the cell.
        let start = |corner: &str, centre: &str| match (said.get(corner), said.get(centre)) {
            (Some(_), Some(_)) => Err(format!("its header says where it starts twice, by `{corner}` and by `{centre}`")),
            (Some(v), None) => Ok(real(corner, v)? + cell / 2.0),
            (None, Some(v)) => real(centre, v),
            (None, None) => Err(missing(&format!("`{corner}` or `{centre}`"))),
        };
        let (x, y) = (start("xllcorner", "xllcenter")?, start("yllcorner", "yllcenter")?);
        let no_data = match said.get("nodata_value") {
            Some(t) => Mark::Written(t.parse().map_err(|_| format!("its `NODATA_value` isn't a number: {t}"))?),
            None => Mark::Unsaid,
        };
        Ok(Header { cols, rows, x, y, cell, no_data })
    }

    /// The heights after header `h`, every one of them read and those of `part` kept.
    pub fn cells(mut self, h: &Header, part: Part, budget: &Budget) -> Result<Cells, String> {
        let mut kept =
            Kept::new(h, part, [1.0, 0.0], |mark| format!("When it marks a cell without one, the header says so: `NODATA_value {mark}`"));
        for r in 0..h.rows {
            budget.check()?;
            for c in 0..h.cols {
                if !self.next()? {
                    return Err(format!(
                        "it is cut short: it has {} heights, and its header says {} columns by {} rows, which is {}",
                        r * h.cols + c,
                        h.cols,
                        h.rows,
                        h.rows * h.cols
                    ));
                }
                let Some(v) = number(&self.word) else {
                    return Err(format!("row {}, column {}: `{}` isn't a number", r + 1, c + 1, shown(&self.word)));
                };
                kept.take((r, c), v, || super::clean(&String::from_utf8_lossy(&self.word), MAX_WORD))?;
            }
        }
        if self.next()? {
            return Err(format!("it has more heights than the {} columns by {} rows its header says", h.cols, h.rows));
        }
        Ok(kept.done())
    }
}

/// The heights of a part of a grid as they are read, whatever the file: the rows from the north, as it has them.
pub(super) struct Kept<'a> {
    header: &'a Header,
    part: Part,
    /// What a number is multiplied by, and what is then added, to be metres.
    metres: [f64; 2],
    /// What to do about a number that is no height, given it.
    mark: fn(&str) -> String,
    z: Vec<f64>,
    unsaid: bool,
}

impl<'a> Kept<'a> {
    pub fn new(header: &'a Header, part: Part, metres: [f64; 2], mark: fn(&str) -> String) -> Kept<'a> {
        Kept { header, part, metres, mark, z: vec![f64::NAN; part.cols * part.rows], unsaid: false }
    }

    /// Takes number `v`, at row `r` from the north and column `c`, if it is of the part; one that is no height is refused, `text`
    /// writing it.
    pub fn take(&mut self, (r, c): (usize, usize), v: f64, text: impl Fn() -> String) -> Result<(), String> {
        let (h, part) = (self.header, self.part);
        if h.missing(v) {
            self.unsaid |= h.no_data == Mark::Unsaid;
            return Ok(());
        }
        self.unsaid |= h.no_data == Mark::Nothing && v == NO_DATA;
        let z = v * self.metres[0] + self.metres[1];
        if !z.is_finite() || z.abs() > MAX_HEIGHT {
            // Whole, to be put in the file as it is.
            let mark = text();
            let is = if v.is_finite() { "is no ground's height in metres" } else { "isn't a finite number" };
            return Err(format!("row {}, column {}: {mark} {is}. {}", r + 1, c + 1, (self.mark)(&mark)));
        }
        let row = (h.rows - 1 - r).checked_sub(part.row).filter(|row| *row < part.rows);
        let col = c.checked_sub(part.col).filter(|col| *col < part.cols);
        if let Some(kept) = row.zip(col).and_then(|(row, col)| self.z.get_mut(row * part.cols + col)) {
            *kept = z;
        }
        Ok(())
    }

    pub fn done(self) -> Cells {
        Cells { cols: self.part.cols, rows: self.part.rows, z: self.z, unsaid: self.unsaid }
    }
}

/// A part of a grid: its first column, from the west, and row, from the south, and how many of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub col: usize,
    pub row: usize,
    pub cols: usize,
    pub rows: usize,
}

impl Part {
    /// All of grid `h`.
    pub fn whole(h: &Header) -> Part {
        Part { col: 0, row: 0, cols: h.cols, rows: h.rows }
    }

    /// What of grid `h` lies round `ring`, in a frame of the whole of it; none when they don't meet.
    pub fn round(h: &Header, ring: &[P2], cell: f64) -> Option<Part> {
        let [x0, y0, x1, y1] = geom::ring_box(ring, 0.0).map(|v| v / cell);
        let span = |lo: f64, hi: f64, n: usize| {
            let last = (n - 1) as f64;
            let (lo, hi) = (lo.floor().max(0.0), hi.ceil().min(last));
            (lo < hi).then_some((lo as usize, (hi - lo) as usize + 1))
        };
        let ((col, cols), (row, rows)) = (span(x0, x1, h.cols)?, span(y0, y1, h.rows)?);
        Some(Part { col, row, cols, rows })
    }
}

/// Where a part of a grid lies: from its own millimetres, east and north of the middle of its lower left cell, to the project's.
#[derive(Clone, Debug)]
pub struct Frame {
    site: Georeference,
    /// The middle of the lower left cell on the map, mm.
    origin: (f64, f64),
    /// How wide a cell is in the project, mm.
    pub cell: f64,
}

impl Frame {
    /// The frame of the part of `h` from its column `col` and row `row`, `unit` being metres to a unit of its map system.
    pub fn new(site: &Georeference, h: &Header, (col, row): (usize, usize), unit: f64) -> Result<Frame, String> {
        let mm = unit * 1000.0;
        let cell = h.cell * mm / site.scale;
        if !CELL.contains(&cell) {
            return Err(format!("its `cellsize` makes cells {cell} mm wide: ground is made from cells of 10 mm to 10 km"));
        }
        // Each cell's place on the map is worked out whole before the site's is taken off it.
        let at = |start: f64, n: usize| (start + n as f64 * h.cell) * mm;
        Ok(Frame { site: site.clone(), origin: (at(h.x, col), at(h.y, row)), cell })
    }

    pub fn to_project(&self, p: P2) -> P2 {
        let [x, y, _] = self.site.to_internal([self.origin.0 + p.0 * self.site.scale, self.origin.1 + p.1 * self.site.scale, 0.0]);
        P2(x, y)
    }

    pub fn from_project(&self, q: P2) -> P2 {
        let [e, n, _] = self.site.to_shared([q.0, q.1, 0.0]);
        P2((e - self.origin.0) / self.site.scale, (n - self.origin.1) / self.site.scale)
    }

    /// The corners of `part`'s box, in the frame.
    pub fn corners(&self, part: Part) -> [P2; 4] {
        let (x, y) = ((part.cols - 1) as f64 * self.cell, (part.rows - 1) as f64 * self.cell);
        [P2(0.0, 0.0), P2(x, 0.0), P2(x, y), P2(0.0, y)]
    }
}

/// The heights of a part of a grid, metres, row after row from its lower left cell; not a number, none.
#[derive(Clone, Debug)]
pub struct Cells {
    cols: usize,
    rows: usize,
    z: Vec<f64>,
    /// Whether it has the format's own mark, the file giving none: a cell without a height, or by `Mark::Nothing` a height.
    pub unsaid: bool,
}

/// The ground a grid makes, in its part's frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Ground {
    /// Its outline, counter-clockwise, and the holes in it.
    pub outline: Vec<P2>,
    pub holes: Vec<Vec<P2>>,
    /// Its points with their heights, metres: every corner of its outline and its holes, and cells inside.
    pub points: Vec<(P2, f64)>,
    /// Every how many cells one was taken, and how many cells its edges and holes are drawn to.
    pub step: usize,
    pub blocks: usize,
    /// How many pieces apart from it were left out, and their area, mm².
    pub left_out: (usize, f64),
}

impl Ground {
    /// Its area, mm².
    pub fn area(&self) -> f64 {
        geom::area(&self.outline).abs() - self.holes.iter().map(|h| geom::area(h).abs()).sum::<f64>()
    }
}

/// Every `step`th of `n` lines, the last always.
fn lines(n: usize, step: usize) -> Vec<usize> {
    let mut out: Vec<usize> = (0..n - 1).step_by(step).collect();
    out.push(n - 1);
    out
}

/// Blocks of cells: the lines between them, and whether every cell of each has a height.
struct Blocks {
    xs: Vec<usize>,
    ys: Vec<usize>,
    whole: Vec<bool>,
}

impl Blocks {
    fn is(&self, i: usize, j: usize) -> bool {
        i + 1 < self.xs.len() && self.whole.get(j * (self.xs.len() - 1) + i).copied().unwrap_or(false)
    }

    /// Whether the block `p` lies in, in cells, is whole.
    fn holds(&self, p: P2) -> bool {
        let place = |lines: &[usize], v: f64| lines.partition_point(|l| *l as f64 <= v).checked_sub(1);
        place(&self.xs, p.0).zip(place(&self.ys, p.1)).is_some_and(|(i, j)| self.is(i, j))
    }

    /// Takes a block away wherever two meet at a corner and at nothing else, until none do: an outline may not touch itself.
    fn part_corners(&mut self) {
        let wide = self.xs.len() - 1;
        let mut again: Vec<(usize, usize)> = Vec::new();
        let pinched = |b: &Blocks, i: usize, j: usize| {
            let [sw, se, nw, ne] = [b.is(i - 1, j - 1), b.is(i, j - 1), b.is(i - 1, j), b.is(i, j)];
            if sw && ne && !se && !nw {
                Some((i, j))
            } else if se && nw && !sw && !ne {
                Some((i - 1, j))
            } else {
                None
            }
        };
        for j in 1..self.ys.len() - 1 {
            for i in 1..self.xs.len() - 1 {
                again.push((i, j));
                while let Some((i, j)) = again.pop() {
                    let Some((x, y)) = pinched(self, i, j) else { continue };
                    if let Some(b) = self.whole.get_mut(y * wide + x) {
                        *b = false;
                    }
                    let inner = |(i, j): &(usize, usize)| (1..self.xs.len() - 1).contains(i) && (1..self.ys.len() - 1).contains(j);
                    again.extend([(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)].iter().filter(|c| inner(c)));
                }
            }
        }
    }

    /// Takes a whole block away beside each of `pinches`, places in cells where the edge of the whole ones meets something else's at
    /// a point, so that what was two there is one: whether there was any to take. `slack` is how near, in cells, is at a line.
    fn part(&mut self, pinches: &[P2], slack: f64) -> bool {
        let wide = self.xs.len() - 1;
        let before = |lines: &[usize], v: f64| lines.partition_point(|l| *l as f64 <= v);
        let mut any = false;
        for p in pinches {
            // The blocks round it, two each way when it is on a line, numbered from 1: what is past the grid is a block too, not whole.
            let round = |lines: &[usize], v: f64| [before(lines, v - slack), before(lines, v + slack)];
            let ([x0, x1], [y0, y1]) = (round(&self.xs, p.0), round(&self.ys, p.1));
            let is = |x: usize, y: usize| x > 0 && y > 0 && self.is(x - 1, y - 1);
            // One beside a gap. Where none is, the edge isn't the blocks'.
            let one = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)]
                .into_iter()
                .find(|&(x, y)| is(x, y) && (!is(x0 + x1 - x, y) || !is(x, y0 + y1 - y)));
            if let Some(b) = one.and_then(|(x, y)| self.whole.get_mut((y - 1) * wide + x - 1)) {
                *b = false;
                any = true;
            }
        }
        if any {
            self.part_corners();
        }
        any
    }

    /// The edges round the whole blocks, each as long as it runs, in cells; none past `most` of them.
    fn edges(&self, most: usize) -> Option<Vec<(P2, P2)>> {
        let mut out = Vec::new();
        for lying in [true, false] {
            let (along, across) = if lying { (&self.xs, &self.ys) } else { (&self.ys, &self.xs) };
            let is = |i: usize, j: usize| if lying { self.is(i, j) } else { self.is(j, i) };
            let point = |i: usize, j: usize| {
                let (a, b) = (along.get(i).copied().unwrap_or(0) as f64, across.get(j).copied().unwrap_or(0) as f64);
                if lying { P2(a, b) } else { P2(b, a) }
            };
            for j in 0..across.len() {
                let mut from = None;
                for i in 0..along.len() {
                    let edge = i + 1 < along.len() && is(i, j) != (j > 0 && is(i, j - 1));
                    match (edge, from) {
                        (true, None) => from = Some(i),
                        (false, Some(start)) => {
                            out.push((point(start, j), point(i, j)));
                            from = None;
                            if out.len() > most {
                                return None;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        Some(out)
    }
}

/// The points a ground is made of, none within `TOL` of another: near ones are one corner of a triangulation.
#[derive(Default)]
struct Spots {
    all: Vec<(P2, f64)>,
    near: HashMap<(i64, i64), Vec<P2>>,
}

impl Spots {
    /// Adds `p` at height `z`: whether there was none near it yet.
    fn add(&mut self, p: P2, z: f64) -> bool {
        let (x, y) = ((p.0 / TOL).floor() as i64, (p.1 / TOL).floor() as i64);
        let taken = (x - 1..=x + 1)
            .flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y)))
            .any(|k| self.near.get(&k).is_some_and(|at| at.iter().any(|q| q.dist(p) <= TOL)));
        if !taken {
            self.near.entry((x, y)).or_default().push(p);
            self.all.push((p, z));
        }
        !taken
    }
}

/// The largest piece of ground on whole `blocks`, `edges` the edges round them, inside `clip` unless it is empty; and how many
/// others there are, with their area, mm².
fn largest(blocks: &Blocks, edges: &[(P2, P2)], cell: f64, clip: &[P2]) -> Option<(geom::Region, (usize, f64))> {
    if edges.is_empty() {
        return None;
    }
    let segments: Vec<(P2, P2)> = edges.iter().map(|(a, b)| (*a * cell, *b * cell)).chain(geom::ring_edges(clip)).collect();
    // The pieces of ground: the faces of those lines that lie on whole blocks and inside the clip. No edge of either crosses one.
    let rings = geom::faces(&segments, TOL);
    let faces = Faces::new(rings.clone());
    let mut pieces: Vec<geom::Region> = rings
        .iter()
        .filter(|f| geom::area(f) > TOL * TOL)
        .filter_map(|f| {
            // A place just inside it, that is in no face within it. Off its longest edges first: near ends are one in a face, so a
            // place off a short edge may be on the other side of the boundary as it was given.
            let mut edges: Vec<(P2, P2)> = geom::ring_edges(f).collect();
            edges.sort_by(|(a, b), (c, d)| c.dist(*d).total_cmp(&a.dist(*b)));
            let mut inside = edges.into_iter().flat_map(|(a, b)| {
                let reach = a.dist(b).min(cell);
                [0.1, 0.01, 0.001].map(|by| (a + b) * 0.5 + (b - a).unit().perp() * (reach * by))
            });
            let (p, region) = inside.find_map(|p| faces.region_in(p, TOL).filter(|r| r.outer == *f).map(|r| (p, r)))?;
            let on = blocks.holds(p * (1.0 / cell)) && (clip.is_empty() || geom::contains(clip, p));
            on.then_some(region)
        })
        .collect();
    pieces.sort_by(|a, b| b.area().total_cmp(&a.area()));
    let mut pieces = pieces.into_iter();
    let first = pieces.next()?;
    let left_out = pieces.map(|p| p.area()).filter(|a| *a > 1e4).fold((0, 0.0), |(n, sum), a| (n + 1, sum + a));
    Some((first, left_out))
}

impl Cells {
    /// The height of column `c` and row `r`, if it has one.
    fn at(&self, c: usize, r: usize) -> Option<f64> {
        self.z.get(r * self.cols + c).copied().filter(|z| c < self.cols && !z.is_nan())
    }

    /// The height at `p`, in cells: between the four round it, by how near each is.
    fn between(&self, p: P2) -> Option<f64> {
        let place = |v: f64, n: usize| {
            let v = v.clamp(0.0, (n - 1) as f64);
            // On a line of cells it is theirs alone.
            let v = if (v - v.round()).abs() < 1e-6 { v.round() } else { v };
            let i = (v.floor() as usize).min(n - 2);
            (i, v - i as f64)
        };
        let ((c, x), (r, y)) = (place(p.0, self.cols), place(p.1, self.rows));
        let four = [(c, r, (1.0 - x) * (1.0 - y)), (c + 1, r, x * (1.0 - y)), (c, r + 1, (1.0 - x) * y), (c + 1, r + 1, x * y)];
        let (sum, weight) = four
            .iter()
            .filter(|(_, _, w)| *w > 0.0)
            .filter_map(|(c, r, w)| self.at(*c, *r).map(|z| (z * w, *w)))
            .fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
        (weight > 0.0).then_some(sum / weight)
    }

    /// The cells in blocks of `size`, each whole when every cell in it and round its edge has a height. `empty` is how many
    /// cells before each, by column and by row, have none.
    fn blocks(&self, size: usize, empty: &[u32]) -> Blocks {
        let (xs, ys) = (lines(self.cols, size), lines(self.rows, size));
        let upto = |c: usize, r: usize| empty.get(r * (self.cols + 1) + c).copied().unwrap_or(0);
        let whole = ys
            .windows(2)
            .flat_map(|y| xs.windows(2).map(move |x| (x[0], y[0], x[1] + 1, y[1] + 1)))
            .map(|(x0, y0, x1, y1)| upto(x1, y1) + upto(x0, y0) == upto(x0, y1) + upto(x1, y0))
            .collect();
        let mut out = Blocks { xs, ys, whole };
        out.part_corners();
        out
    }

    /// The ground of these cells, `cell` mm wide, inside `clip` when there is one, of every `step`th cell each way or of as many
    /// more as a triangulation takes.
    pub fn ground(&self, cell: f64, clip: Option<&[P2]>, step: usize) -> Result<Ground, String> {
        let mut empty = vec![0u32; (self.cols + 1) * (self.rows + 1)];
        for r in 0..self.rows {
            let mut run = 0;
            for c in 0..self.cols {
                run += u32::from(self.at(c, r).is_none());
                let before = empty.get(r * (self.cols + 1) + c + 1).copied().unwrap_or(0);
                if let Some(e) = empty.get_mut((r + 1) * (self.cols + 1) + c + 1) {
                    *e = before + run;
                }
            }
        }
        // Edges to the cell, or to as many more as leave few enough of them.
        let mut size = 1;
        let (mut blocks, mut edges) = loop {
            let blocks = self.blocks(size, &empty);
            if let Some(edges) = blocks.edges(MAX_EDGES) {
                break (blocks, edges);
            }
            size *= 2;
        };
        drop(empty);
        let coarse = if size > 1 {
            format!(" (its holes are too many to draw to less than {size} cells: fill the small ones first)")
        } else {
            String::new()
        };
        let none = || {
            format!(
                "it makes no ground{}: nowhere have four cells together a height{coarse}",
                if clip.is_some() { " inside the boundary" } else { "" }
            )
        };
        let clip = clip.unwrap_or_default();
        let mut partings = 0;
        let (geom::Region { outer, holes }, left_out) = loop {
            let (region, left_out) = largest(&blocks, &edges, cell, clip).ok_or_else(none)?;
            // The boundary may pass through a corner of a hole, where the ground would touch itself: it stops a block short of there.
            let mut met = Spots::default();
            let pinches = std::iter::once(&region.outer).chain(&region.holes).flatten().filter(|p| !met.add(**p, 0.0));
            let pinches: Vec<P2> = pinches.map(|p| *p * (1.0 / cell)).collect();
            partings += 1;
            if partings > MAX_PARTINGS || !blocks.part(&pinches, 2.0 * TOL / cell) {
                break (region, left_out);
            }
            edges = blocks.edges(usize::MAX).unwrap_or_default();
        };
        let (outline, holes) = (drop_straight(outer), holes.into_iter().map(drop_straight).collect::<Vec<_>>());

        let mut made = Ground { outline, holes, points: Vec::new(), step: step.max(1), blocks: size, left_out };
        let fits = (made.area() / (cell * cell) / MAX_CORNERS as f64).sqrt().floor();
        // The first step whose points a triangulation takes: looked for by leaps, each twice the last, then between the last two.
        let last = self.cols.max(self.rows);
        let (mut under, mut leap) = (made.step.max(fits as usize), 1);
        let mut points = self.points(cell, &made, under)?;
        made.step = under;
        while points.is_none() {
            if made.step >= last {
                return Err(format!(
                    "its outline and holes have more corners than the {MAX_TOPO_POINTS} points a toposolid holds: clip it with a simpler `boundary`"
                ));
            }
            under = made.step;
            made.step = (under + leap).min(last);
            leap *= 2;
            points = self.points(cell, &made, made.step)?;
        }
        while made.step - under > 1 {
            let between = under.midpoint(made.step);
            match self.points(cell, &made, between)? {
                None => under = between,
                some => (made.step, points) = (between, some),
            }
        }
        made.points = points.unwrap_or_default();
        Ok(made)
    }

    /// The points of ground `g` with one cell in `step` taken: its rings' corners, where its rings cross the lines of those cells, and
    /// those cells inside it. None as soon as there are more than a triangulation takes.
    fn points(&self, cell: f64, g: &Ground, step: usize) -> Result<Option<Vec<(P2, f64)>>, String> {
        let (cols, rows) = (lines(self.cols, step), lines(self.rows, step));
        let height = |p: P2| self.between(p * (1.0 / cell)).ok_or_else(|| "its edge runs where it has no height".to_string());
        // The lines from `a` to `b`, mm, `a`'s own too when `with` it.
        let between = |lines: &[usize], a: f64, b: f64, with: bool| {
            let (lo, hi) = (a.min(b), a.max(b));
            let from = lines.partition_point(|l| *l as f64 * cell < lo || (!with && *l as f64 * cell <= lo));
            from..lines.partition_point(|l| (*l as f64 * cell) < hi).max(from)
        };
        let on = |lines: &[usize], i: usize| lines.get(i).copied().unwrap_or(0) as f64 * cell;
        let mut spots = Spots::default();
        // Where each row goes in and out of the ground.
        let mut cuts: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
        for (a, b) in std::iter::once(&g.outline).chain(&g.holes).flat_map(|r| geom::ring_edges(r)) {
            spots.add(a, height(a)?);
            let across = between(&cols, a.0, b.0, false).map(|i| on(&cols, i));
            let across = across.map(|x| P2(x, a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)));
            let up = between(&rows, a.1, b.1, false).map(|i| on(&rows, i));
            let up = up.map(|y| P2(a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1), y));
            for p in across.chain(up) {
                spots.add(p, height(p)?);
                if spots.all.len() > MAX_CORNERS {
                    return Ok(None);
                }
            }
            for i in between(&rows, a.1, b.1, true) {
                cuts.entry(i).or_default().push(a.0 + (on(&rows, i) - a.1) * (b.0 - a.0) / (b.1 - a.1));
            }
        }
        for (i, mut cuts) in cuts {
            let (y, r) = (on(&rows, i), rows.get(i).copied().unwrap_or(0));
            cuts.sort_by(f64::total_cmp);
            for inside in cuts.as_chunks::<2>().0 {
                for j in between(&cols, inside[0], inside[1], false) {
                    if let Some(z) = self.at(cols.get(j).copied().unwrap_or(0), r) {
                        spots.add(P2(on(&cols, j), y), z);
                    }
                }
                if spots.all.len() > MAX_CORNERS {
                    return Ok(None);
                }
            }
        }
        Ok((spots.all.len() <= MAX_CORNERS).then_some(spots.all))
    }

    /// How many of the cells stand on a ground of `faces`, each a convex ring in the frame, and the furthest one is off it, mm,
    /// with where: `off` tells how far height `z` at a place is from the face of that number.
    pub fn furthest(&self, cell: f64, faces: &[Vec<P2>], off: impl Fn(usize, P2, f64) -> f64) -> (usize, f64, Option<P2>) {
        // A cell on an edge is on both sides of it, whatever the arithmetic leaves.
        const SLACK: f64 = 1e-6;
        let mut seen = vec![false; self.z.len()];
        let (mut on, mut most, mut at) = (0, 0.0, None);
        for (i, ring) in faces.iter().enumerate() {
            let ring: Vec<P2> = ring.iter().map(|p| *p * (1.0 / cell)).collect();
            let [_, y0, _, y1] = geom::ring_box(&ring, SLACK);
            let whole = |lo: f64, hi: f64, n: usize| (lo.ceil().max(0.0) as usize)..((hi.floor() + 1.0).max(0.0) as usize).min(n);
            for r in whole(y0, y1, self.rows) {
                let y = r as f64;
                let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
                for (a, b) in geom::ring_edges(&ring).filter(|(a, b)| a.1.min(b.1) - SLACK <= y && y <= a.1.max(b.1) + SLACK) {
                    let flat = (b.1 - a.1).abs() <= SLACK;
                    let cut = a.0 + (b.0 - a.0) * ((y - a.1) / (b.1 - a.1)).clamp(0.0, 1.0);
                    for x in if flat { [a.0, b.0] } else { [cut, cut] } {
                        (x0, x1) = (x0.min(x), x1.max(x));
                    }
                }
                if x0 > x1 {
                    continue;
                }
                for c in whole(x0 - SLACK, x1 + SLACK, self.cols) {
                    let Some(z) = self.at(c, r) else { continue };
                    if let Some(s) = seen.get_mut(r * self.cols + c).filter(|s| !**s) {
                        *s = true;
                        on += 1;
                    }
                    let p = P2(c as f64 * cell, y * cell);
                    let by = off(i, p, z).abs();
                    if by > most {
                        (most, at) = (by, Some(p));
                    }
                }
            }
        }
        (on, most, at)
    }
}
