//! Terrain from a GeoTIFF (`gis/geotiff.rs`): the ground it makes is the one the same cells make as an ESRI ASCII grid, and what
//! isn't read is refused by its name. The files are written here, byte by byte and by no TIFF library, on an invented site.

use std::collections::BTreeMap;
use std::io::Write;

use serde_json::{Value, json};

use crate::engine::Session;
use crate::geom;
use crate::gis_terrain_tests::{EAST, NORTH, asc, ground, height, high, near, plane, with};
use crate::gis_tests::{fails, notes, placed, run, write};

/// What a tag holds.
#[derive(Clone)]
enum Tag {
    Short(Vec<u16>),
    Long(Vec<u32>),
    Double(Vec<f64>),
    Text(String),
    /// One value of a type TIFF doesn't have.
    Odd(u16),
}
use Tag::{Double, Long, Odd, Short, Text};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Float,
    Signed,
    Unsigned,
}

/// How a raster is written. Its cells are 5 m, the middle of the lower left one on the site's origin.
#[derive(Clone)]
struct Raster {
    size: (usize, usize),
    kind: Kind,
    /// Tiles of so many cells, or strips of so many rows.
    block: (usize, usize),
    tiled: bool,
    packing: u16,
    predictor: u16,
    little: bool,
    big: bool,
    /// Tags besides, or in the place of, those it has.
    tags: Vec<(u16, Tag)>,
    without: Vec<u16>,
    /// Strips or tiles it leaves out, and says so.
    sparse: Vec<usize>,
}

const KEYS: [u16; 12] = [1, 1, 0, 2, 1024, 0, 1, 1, 3072, 0, 1, 7791];

fn raster(cols: usize, rows: usize) -> Raster {
    Raster {
        size: (cols, rows),
        kind: Kind::Float,
        block: (0, 3),
        tiled: false,
        packing: 1,
        predictor: 1,
        little: true,
        big: false,
        tags: Vec::new(),
        without: Vec::new(),
        sparse: Vec::new(),
    }
}

/// Geo keys, each a code.
fn keys(codes: &[(u16, u16)]) -> (u16, Tag) {
    let mut all = vec![1, 1, 0, codes.len() as u16];
    all.extend(codes.iter().flat_map(|(k, v)| [*k, 0, 1, *v]));
    (34_735, Short(all))
}

fn no_data(text: &str) -> (u16, Tag) {
    (42_113, Text(text.into()))
}

fn metadata(items: &str) -> (u16, Tag) {
    (42_112, Text(format!("<GDALMetadata>\n{items}\n</GDALMetadata>")))
}

/// LZW as TIFF 6.0 describes it: codes of 9 bits, and of one more each time the table outgrows them, cleared when it is full.
fn lzw(bytes: &[u8]) -> Vec<u8> {
    let (mut bits, mut table, mut next, mut long) = (Vec::new(), BTreeMap::new(), 258u16, 9);
    let mut put = |code: u16, long: u32| bits.extend((0..long).rev().map(|i| (code >> i & 1) as u8));
    put(256, long);
    let mut last = u16::from(bytes[0]);
    for b in &bytes[1..] {
        if let Some(code) = table.get(&(last, *b)) {
            last = *code;
            continue;
        }
        put(last, long);
        table.insert((last, *b), next);
        last = u16::from(*b);
        next += 1;
        if next == 4095 {
            put(256, long);
            table.clear();
            (next, long) = (258, 9);
        } else if next == 1 << long {
            long += 1;
        }
    }
    put(last, long);
    put(257, if next + 1 == 1 << long { long + 1 } else { long });
    bits.chunks(8).map(|b| b.iter().enumerate().fold(0, |byte, (i, bit)| byte | bit << (7 - i))).collect()
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut to = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    to.write_all(bytes).unwrap();
    to.finish().unwrap()
}

impl Raster {
    fn with(mut self, tag: (u16, Tag)) -> Raster {
        self.tags.push(tag);
        self
    }

    fn bytes(&self, v: u64, size: usize) -> Vec<u8> {
        if self.little { v.to_le_bytes()[..size].to_vec() } else { v.to_be_bytes()[8 - size..].to_vec() }
    }

    /// A row of a strip or a tile, by the predictor.
    fn row(&self, row: &[f64]) -> Vec<u8> {
        let size = if self.kind == Kind::Float { 4 } else { 2 };
        let bits = |v: &f64| match self.kind {
            Kind::Float => u64::from((*v as f32).to_bits()),
            Kind::Signed => u64::from(*v as i16 as u16),
            Kind::Unsigned => u64::from(*v as u16),
        };
        let words: Vec<u64> = row.iter().map(bits).collect();
        let mask = (1u64 << (8 * size)) - 1;
        match self.predictor {
            3 => {
                // Each number's first bytes, then all their seconds, and each byte less the one before.
                let planes: Vec<u8> = (0..size).rev().flat_map(|k| words.iter().map(move |w| (w >> (8 * k)) as u8)).collect();
                planes.iter().enumerate().map(|(i, b)| if i == 0 { *b } else { b.wrapping_sub(planes[i - 1]) }).collect()
            }
            2 => {
                let less = |i: usize| if i == 0 { words[0] } else { words[i].wrapping_sub(words[i - 1]) & mask };
                (0..words.len()).flat_map(|i| self.bytes(less(i), size)).collect()
            }
            _ => words.iter().flat_map(|w| self.bytes(*w, size)).collect(),
        }
    }

    /// The strips or the tiles of cells `z`, by column and row from the south west. What pads a tile is a height no ground has.
    fn blocks(&self, z: &dyn Fn(usize, usize) -> f64) -> Vec<Vec<u8>> {
        let (cols, rows) = self.size;
        let (wide, tall) = if self.tiled { self.block } else { (cols, self.block.1) };
        let mut out = Vec::new();
        for j in 0..rows.div_ceil(tall) {
            for i in 0..cols.div_ceil(wide) {
                let mut raw = Vec::new();
                for r in j * tall..if self.tiled { (j + 1) * tall } else { rows.min((j + 1) * tall) } {
                    let cell = |c: usize| if c < cols && r < rows { z(c, rows - 1 - r) } else { 31_000.0 };
                    raw.extend(self.row(&(i * wide..(i + 1) * wide).map(cell).collect::<Vec<f64>>()));
                }
                out.push(match self.packing {
                    5 => lzw(&raw),
                    8 | 32_946 => deflate(&raw),
                    _ => raw,
                });
            }
        }
        out
    }

    fn own_tags(&self, places: Vec<u32>, lengths: Vec<u32>) -> BTreeMap<u16, Tag> {
        let (cols, rows) = self.size;
        let (bits, format) = match self.kind {
            Kind::Float => (32, 3),
            Kind::Signed => (16, 2),
            Kind::Unsigned => (16, 1),
        };
        let north = NORTH + 5.0 * (rows as f64 - 0.5);
        let mut tags = BTreeMap::from([
            (256, Long(vec![cols as u32])),
            (257, Short(vec![rows as u16])),
            (258, Short(vec![bits])),
            (259, Short(vec![self.packing])),
            (262, Short(vec![1])),
            (277, Short(vec![1])),
            (317, Short(vec![self.predictor])),
            (339, Short(vec![format])),
            (33_550, Double(vec![5.0, 5.0, 0.0])),
            (33_922, Double(vec![0.0, 0.0, 0.0, EAST - 2.5, north, 0.0])),
            (34_735, Short(KEYS.to_vec())),
        ]);
        if self.tiled {
            tags.extend([(322, Short(vec![self.block.0 as u16])), (323, Short(vec![self.block.1 as u16]))]);
            tags.extend([(324, Long(places)), (325, Long(lengths))]);
        } else {
            tags.extend([(278, Long(vec![self.block.1 as u32])), (273, Long(places)), (279, Long(lengths))]);
        }
        tags.extend(self.tags.iter().cloned());
        tags.retain(|t, _| !self.without.contains(t));
        tags
    }

    /// The file: its cells, and a directory for it and for each of `more`. With it, where each directory says the next one is.
    fn file_of(&self, z: &dyn Fn(usize, usize) -> f64, more: &[Raster]) -> (Vec<u8>, Vec<usize>) {
        let mut out = if self.little { b"II".to_vec() } else { b"MM".to_vec() };
        out.extend(self.bytes(if self.big { 43 } else { 42 }, 2));
        if self.big {
            out.extend(self.bytes(8, 2));
            out.extend([0, 0]);
        }
        let offset = if self.big { 8 } else { 4 };
        let mut next = vec![out.len()];
        out.extend(vec![0; offset]);
        for raster in std::iter::once(self).chain(more) {
            let (mut places, mut lengths) = (Vec::new(), Vec::new());
            for (n, block) in raster.blocks(z).into_iter().enumerate() {
                let there = !raster.sparse.contains(&n);
                places.push(if there { out.len() as u32 } else { 0 });
                lengths.push(if there { block.len() as u32 } else { 0 });
                out.extend(if there { block } else { Vec::new() });
            }
            let mut entries = Vec::new();
            let tags = raster.own_tags(places, lengths);
            entries.extend(self.bytes(tags.len() as u64, if self.big { 8 } else { 2 }));
            for (tag, value) in tags {
                let (kind, count, bytes) = match value {
                    Short(v) => (3, v.len(), v.iter().flat_map(|v| self.bytes(u64::from(*v), 2)).collect::<Vec<u8>>()),
                    Long(v) => (4, v.len(), v.iter().flat_map(|v| self.bytes(u64::from(*v), 4)).collect()),
                    Double(v) => (12, v.len(), v.iter().flat_map(|v| self.bytes(v.to_bits(), 8)).collect()),
                    Odd(kind) => (u64::from(kind), 1, vec![0; offset]),
                    Text(t) => (2, t.len() + 1, t.bytes().chain([0]).collect()),
                };
                entries.extend(self.bytes(u64::from(tag), 2));
                entries.extend(self.bytes(kind, 2));
                entries.extend(self.bytes(count as u64, offset));
                if bytes.len() <= offset {
                    entries.extend(bytes.iter().copied().chain(std::iter::repeat(0)).take(offset));
                } else {
                    entries.extend(self.bytes(out.len() as u64, offset));
                    out.extend(bytes);
                }
            }
            let (from, here) = (*next.last().unwrap(), self.bytes(out.len() as u64, offset));
            out[from..from + offset].copy_from_slice(&here);
            next.push(out.len() + entries.len());
            out.extend(entries);
            out.extend(vec![0; offset]);
        }
        (out, next)
    }

    fn file(&self, z: impl Fn(usize, usize) -> f64) -> Vec<u8> {
        self.file_of(&z, &[]).0
    }
}

/// Ground in eighths of a metre, which a float and three decimals both hold, over the cells by column and row from the south west.
fn eighths(c: usize, r: usize) -> f64 {
    let (x, y) = (c as f64, r as f64);
    118.0 + ((x * 0.31).sin() * 24.0 + (y * 0.23).cos() * 16.0 + x * 3.0).round() / 8.0
}

fn tilted(c: usize, r: usize) -> f64 {
    plane(c as f64 * 5.0, r as f64 * 5.0)
}

fn import(s: &mut Session, name: &str, file: &[u8], more: Value) -> Value {
    run(s, "toposolid_import", with(json!({"file": write("geotiff", name, file)}), more))
}

fn refused(s: &mut Session, name: &str, file: &[u8], more: Value) -> String {
    let e = fails(s, "toposolid_import", with(json!({"file": write("geotiff", name, file)}), more));
    assert!(!e.contains("internal error") && e.len() < 700, "{e}");
    e
}

/// What a toposolid is made of: its outline, its openings and its points.
fn shape(s: &Session, r: &Value) -> Value {
    let t = ground(s, r);
    let points: Vec<_> = t.shape.points.iter().map(|p| [p.at.0, p.at.1, p.z]).collect();
    json!([
        t.boundary.iter().map(|p| [p.0, p.1]).collect::<Vec<_>>(),
        t.openings.iter().map(|o| o.iter().map(|p| [p.0, p.1]).collect::<Vec<_>>()).collect::<Vec<_>>(),
        points
    ])
}

// ---------- the same ground ----------

#[test]
fn a_geotiff_makes_the_ground_the_same_cells_make_as_an_ascii_grid() {
    let (cols, rows) = (23, 19);
    let gone = |c: usize, r: usize| (8..11).contains(&c) && (5..8).contains(&r) || c == 22 && r > 15;
    let whole = |c: usize, r: usize| eighths(c, r).round();
    let boundary = json!([[12_000, 15_000], [90_000, 9_000], [80_000, 60_000], [20_000, 65_000]]);
    let mut made = 0;
    for (kind, mark) in [(Kind::Float, -9999.0), (Kind::Signed, -32_768.0), (Kind::Unsigned, 65_535.0)] {
        let z = |c: usize, r: usize| if kind == Kind::Float { eighths(c, r) } else { whole(c, r) };
        let cell = |x: f64, y: f64| ((x / 5.0) as usize, (y / 5.0) as usize);
        let text = asc((cols, rows), (0.0, 0.0), 5.0, "NODATA_value -9999\n", |x, y| {
            let (c, r) = cell(x, y);
            (!gone(c, r)).then(|| z(c, r))
        });
        for more in [json!({}), json!({"boundary": boundary})] {
            let mut s = high(20.0);
            let own = run(&mut s, "toposolid_import", with(json!({"text": text, "crs": 7791}), more.clone()));
            let own_shape = shape(&s, &own);
            for (tiled, block) in [(false, (0, 1)), (false, (0, 7)), (false, (0, 19)), (true, (16, 16)), (true, (32, 48))] {
                for (packing, predictor) in [(1, 1), (5, 1), (5, 2), (8, 1), (8, 2), (32_946, 1), (5, 3), (8, 3)] {
                    if predictor == 3 && kind != Kind::Float {
                        continue;
                    }
                    for (little, big) in [(true, false), (false, false), (true, true), (false, true)] {
                        let how = Raster { kind, tiled, block, packing, predictor, little, big, ..raster(cols, rows) };
                        let file = how.with(no_data(&mark.to_string())).file(|c, r| if gone(c, r) { mark } else { z(c, r) });
                        let r = import(&mut s, "same.tif", &file, more.clone());
                        let what = format!("{kind:?} {tiled} {block:?} {packing} {predictor} {little} {big}: {r}");
                        assert_eq!((&r["grid"], &r["top"], &r["heights"]), (&own["grid"], &own["top"], &own["heights"]), "{what}");
                        assert!(shape(&s, &r) == own_shape, "{what}");
                        assert_eq!(r["notes"], own["notes"], "{what}");
                        run(&mut s, "undo", json!({}));
                        made += 1;
                    }
                }
            }
        }
    }
    assert_eq!(made, 2 * 5 * 4 * (8 + 6 + 6));
}

#[test]
fn lzw_tiles_that_reach_past_the_last_column_are_read_whatever_is_in_them() {
    let mut s = high(0.0);
    for seed in 0..12usize {
        for (kind, predictor) in [(Kind::Signed, 1), (Kind::Signed, 2), (Kind::Float, 1), (Kind::Float, 2), (Kind::Float, 3)] {
            let (a, b) = (0.05 + seed as f64 * 0.017, 0.21 - seed as f64 * 0.013);
            let z = |c: usize, r: usize| {
                let v = 200.0 + (c as f64 * a).sin() * 30.0 + (r as f64 * b).cos() * 20.0;
                if kind == Kind::Float { (v * 8.0).round() / 8.0 } else { v.round() }
            };
            let how = |packing| Raster { kind, predictor, packing, tiled: true, block: (16, 16), ..raster(20 + seed, 35) };
            let own = import(&mut s, "lzw.tif", &how(8).file(z), json!({}));
            let r = import(&mut s, "lzw.tif", &how(5).file(z), json!({}));
            assert!(shape(&s, &r) == shape(&s, &own) && r["grid"]["cells"] == (20 + seed) * 35, "{seed} {kind:?} {predictor}: {r}");
            assert!(ground(&s, &r).shape.points.iter().all(|p| {
                let [c, k] = [p.at.0, p.at.1].map(|v| (v / 5000.0).round() as usize);
                (p.z / 1e3 + 120.0 - z(c, k)).abs() < 1e-6
            }));
            run(&mut s, "undo", json!({}));
            run(&mut s, "undo", json!({}));
        }
    }
}

#[test]
fn a_geotiff_is_known_by_its_first_bytes_and_a_text_by_that_name_is_a_text() {
    let mut s = high(0.0);
    assert_eq!(import(&mut s, "dtm.dat", &raster(5, 5).file(tilted), json!({}))["points"], 25);
    assert_eq!(import(&mut s, "points.tif", b"0 0 0\n9 0 0\n0 9 1\n", json!({}))["points"], 3);
    // What an elevation grid doesn't take it doesn't either, and `step` it does.
    let file = raster(5, 5).file(tilted);
    let e = refused(&mut s, "dtm.tif", &file, json!({"position": "center"}));
    assert!(e.contains("`position`") && e.contains("elevation grid"), "{e}");
    assert_eq!(import(&mut s, "dtm.tif", &file, json!({"step": 2}))["points"], 9);
}

// ---------- its place ----------

/// The lower left corner of the ground it makes, mm from the site.
fn corner(s: &mut Session, name: &str, file: &[u8]) -> [f64; 2] {
    let r = import(s, name, file, json!({}));
    let b = geom::ring_box(&ground(s, &r).boundary, 0.0);
    [b[0], b[1]].map(|v| (v * 1000.0).round() / 1000.0)
}

#[test]
fn a_pixel_that_is_a_point_lies_half_a_cell_from_one_that_is_an_area() {
    let mut s = high(0.0);
    let keyed = |raster_type: u16| raster(5, 4).with(keys(&[(1024, 1), (1025, raster_type), (3072, 7791)]));
    // The middles of the cells, half a cell in from the corner the file counts from: an area is what a file that doesn't say has.
    assert_eq!(corner(&mut s, "point.tif", &raster(5, 4).file(tilted)), [0.0, 0.0]);
    assert_eq!(corner(&mut s, "point.tif", &keyed(1).file(tilted)), [0.0, 0.0]);
    assert_eq!(corner(&mut s, "point.tif", &keyed(2).file(tilted)), [-2500.0, 2500.0]);
    let e = refused(&mut s, "point.tif", &keyed(7).file(tilted), json!({}));
    assert!(e.contains("raster type"), "{e}");
}

#[test]
fn a_transformation_that_only_scales_and_shifts_is_a_place_and_a_turned_one_is_refused() {
    let mut s = high(0.0);
    let north = NORTH + 17.5;
    let moved = |m: [f64; 16]| Raster { without: vec![33_550, 33_922], ..raster(5, 4) }.with((34_264, Double(m.to_vec())));
    let matrix = |a, b, x, d, e, y| [a, b, 0.0, x, d, e, 0.0, y, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    assert_eq!(corner(&mut s, "place.tif", &moved(matrix(5.0, 0.0, EAST - 2.5, 0.0, -5.0, north)).file(tilted)), [0.0, 0.0]);
    // A tie point needn't be the first corner, nor the only one.
    let tie = |i: f64, j: f64| [i, j, 0.0, EAST - 2.5 + 5.0 * i, north - 5.0 * j, 0.0];
    let tied = |ties: Vec<f64>| raster(5, 4).with((33_922, Double(ties))).file(tilted);
    assert_eq!(corner(&mut s, "place.tif", &tied(tie(3.0, 2.0).to_vec())), [0.0, 0.0]);
    assert_eq!(corner(&mut s, "place.tif", &tied([tie(3.0, 2.0), tie(5.0, 0.0)].concat())), [0.0, 0.0]);

    let bad = |tags: Vec<(u16, Tag)>, without: Vec<u16>| Raster { tags, without, ..raster(5, 4) }.file(tilted);
    let turned = moved(matrix(4.9, 1.0, EAST, 1.0, -4.9, north)).file(tilted);
    let sheared = moved(matrix(5.0, 0.5, EAST, 0.0, -5.0, north)).file(tilted);
    let nan = moved(matrix(5.0, f64::NAN, EAST, 0.0, -5.0, north)).file(tilted);
    let south = moved(matrix(5.0, 0.0, EAST, 0.0, 5.0, north)).file(tilted);
    let mut lift = matrix(5.0, 0.0, EAST, 0.0, -5.0, north);
    lift[10] = 0.01;
    let mut off = tie(3.0, 2.0);
    off[3] += 1.0;
    for (file, words) in [
        (turned, "turned or sheared"),
        (sheared, "turned or sheared"),
        (nan, "turned or sheared"),
        (south, "the wrong way"),
        (moved(lift).file(tilted), "scales its heights"),
        (bad(vec![(34_264, Double(matrix(5.0, 0.0, EAST, 0.0, -5.0, north).to_vec()))], vec![]), "twice"),
        (bad(vec![], vec![33_550]), "control points"),
        (bad(vec![], vec![33_550, 33_922]), ".tfw"),
        (bad(vec![], vec![33_922]), "damaged"),
        (tied([tie(0.0, 0.0), off].concat()), "don't agree"),
        (bad(vec![(33_550, Double(vec![5.0, 4.0, 0.0]))], vec![]), "not square"),
        (bad(vec![(33_550, Double(vec![5.0, 5.0, 2.0]))], vec![]), "scales its heights"),
        (bad(vec![(33_550, Double(vec![5.0, -5.0, 0.0]))], vec![]), "the wrong way"),
        (bad(vec![(33_550, Double(vec![0.0, 0.0, 0.0]))], vec![]), "the wrong way"),
        (bad(vec![(33_550, Double(vec![f64::NAN, 5.0, 0.0]))], vec![]), "no map"),
        (bad(vec![(33_922, Double(vec![0.0, 0.0, 0.0, 1e300, north, 0.0]))], vec![]), "no map"),
        (bad(vec![(33_922, Double(vec![0.0, 0.0, 0.0, EAST, north, 9.0]))], vec![]), "scales its heights"),
    ] {
        let e = refused(&mut s, "place.tif", &file, json!({}));
        assert!(e.contains(words), "{words}: {e}");
    }
}

// ---------- its map system ----------

#[test]
fn a_geotiff_s_map_system_is_its_keys_and_nothing_may_say_another() {
    let mut s = high(0.0);
    let file = raster(5, 5).file(tilted);
    let file_crs = |r: &Value| r["grid"]["file_crs"]["code"].clone();
    // By its keys alone, and by a `crs` that says the same.
    for more in [json!({}), json!({"crs": 7791}), json!({"crs": "EPSG:7791"})] {
        let r = import(&mut s, "keyed.tif", &file, more);
        assert_eq!((file_crs(&r), &r["notes"]), (json!(7791), &json!([])), "{r}");
    }
    // Another one, given or beside it, is refused, whether or not it is the same grid.
    for code in [25_832, 7792, 4326] {
        let e = refused(&mut s, "keyed.tif", &file, json!({"crs": code}));
        assert!(e.contains("EPSG:7791") && e.contains(&format!("EPSG:{code}")) && e.contains("`crs`"), "{e}");
    }
    let beside = |name: &str, prj: &str| write("geotiff", name, prj);
    beside("other.prj", crate::crs::wkt(7792).unwrap());
    let e = refused(&mut s, "other.tif", &file, json!({}));
    assert!(e.contains("EPSG:7791") && e.contains("EPSG:7792") && e.contains(".prj"), "{e}");
    // The same system with its axes named in the other order is the same: the numbers are east then north in both.
    beside("axes.prj", crate::crs::wkt(6707).unwrap());
    assert_eq!(import(&mut s, "axes.tif", &file, json!({}))["notes"], json!([]));
    beside("odd.prj", "Projection UTM\nZone 32\n");
    let r = import(&mut s, "odd.tif", &file, json!({}));
    assert!(file_crs(&r) == 7791 && notes(&r).contains(".prj") && notes(&r).contains("EPSG:7791"), "{r}");

    // One without: as an ASCII grid's, by `crs`, else by its .prj, else refused.
    let bare = Raster { without: vec![34_735], ..raster(5, 5) }.file(tilted);
    let e = refused(&mut s, "bare.tif", &bare, json!({}));
    assert!(e.contains("what map system") && e.contains("`crs`"), "{e}");
    assert_eq!(import(&mut s, "bare.tif", &bare, json!({"crs": 7791}))["notes"], json!([]));
    beside("told.prj", crate::crs::wkt(7791).unwrap());
    assert_eq!(file_crs(&import(&mut s, "told.tif", &bare, json!({}))), 7791);
    // One of its own, without a code: refused, unless `crs` or a .prj says what it is, and then that is said.
    let own = raster(5, 5).with(keys(&[(1024, 1), (3072, 32_767), (3076, 9001)])).file(tilted);
    let e = refused(&mut s, "own.tif", &own, json!({}));
    assert!(e.contains("of its own") && e.contains("`crs`"), "{e}");
    for (name, more) in [("own.tif", json!({"crs": 7791})), ("told.tif", json!({}))] {
        let r = import(&mut s, name, &own, more);
        assert!(notes(&r).contains("of its own") && notes(&r).contains("EPSG:7791"), "{r}");
    }

    // Degrees are never converted, whatever `crs` says, nor is another grid; a grid by another name is, and that is told.
    let coded = |codes: &[(u16, u16)]| raster(5, 5).with(keys(codes)).file(tilted);
    for (codes, more, words) in [
        (vec![(1024, 2), (2048, 4326)], json!({}), "longitude and latitude"),
        (vec![(1024, 2), (2048, 6706)], json!({}), "longitude and latitude"),
        (vec![(2048, 4326)], json!({}), "longitude and latitude"),
        (vec![(1024, 2), (2048, 32_767)], json!({"crs": 7791}), "longitude and latitude"),
        (vec![(1024, 3), (2048, 4978)], json!({"crs": 7791}), "geocentric"),
        (vec![(1024, 1), (3072, 7792)], json!({}), "doesn't convert between them"),
        (vec![(1024, 1), (3072, 1025)], json!({}), "isn't a CRS"),
        // The keys' unit isn't the system's: the numbers can't be told.
        (vec![(1024, 1), (3072, 7791), (3076, 9002)], json!({}), "another unit"),
        (vec![(1024, 1), (3072, 32_767), (3076, 9003)], json!({"crs": 7791}), "another unit"),
        (vec![(1024, 1), (3076, 9002)], json!({"crs": 7791}), "another unit"),
        (vec![(1024, 1), (3072, 7791), (3076, 9999)], json!({}), "unit 9999"),
        (vec![(1024, 1), (3072, 7791), (3072, 7792)], json!({}), "twice"),
    ] {
        let e = refused(&mut s, "codes.tif", &coded(&codes), more);
        assert!(e.contains(words), "{words}: {e}");
    }
    let r = import(&mut s, "codes.tif", &coded(&[(1024, 1), (3072, 25_832)]), json!({}));
    assert!(file_crs(&r) == 25_832 && notes(&r).contains("nothing was corrected"), "{r}");
    let e = refused(&mut Session::new(), "keyed.tif", &file, json!({}));
    assert!(e.contains("map system") && e.contains("location"), "{e}");
}

#[test]
fn a_geotiff_in_feet_is_placed_in_feet_and_its_heights_by_what_it_says() {
    let foot = 1200.0 / 3937.0;
    let mut s = placed(json!({"crs": "EPSG:2263", "eastings": 990_000.0 * foot * 1e3, "northings": 200_000.0 * foot * 1e3}));
    let place = [(33_550, Double(vec![100.0, 100.0, 0.0])), (33_922, Double(vec![0.0, 0.0, 0.0, 989_950.0, 200_250.0, 0.0]))];
    let file = |codes: &[(u16, u16)]| {
        let mut all = vec![(1024, 1), (3072, 2263), (3076, 9003)];
        all.extend(codes);
        Raster { tags: place.to_vec(), ..raster(3, 3) }.with(keys(&all)).file(|c, r| if (c, r) == (2, 0) { 16.0 } else { 10.0 })
    };
    let side = 200.0 * foot;
    // Its heights are metres where nothing says another unit, as an ASCII grid's are.
    let r = import(&mut s, "feet.tif", &file(&[]), json!({}));
    assert!((r["area_m2"].as_f64().unwrap() - side * side).abs() < 0.01 && r["top"] == json!([10_000.0, 16_000.0]), "{r}");
    assert!(notes(&r).contains("heights are read as metres"), "{r}");
    for (unit, by, words) in [(9001, 1.0, ""), (9002, 0.3048, "in feet"), (9003, foot, "in US survey feet")] {
        let r = import(&mut s, "feet.tif", &file(&[(4099, unit)]), json!({}));
        let top = r["top"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
        assert!((top[0] - 1e4 * by).abs() < 0.01 && (top[1] - 1.6e4 * by).abs() < 0.01, "{unit}: {r}");
        assert!(notes(&r).contains(words) && notes(&r).is_empty() == words.is_empty(), "{unit}: {r}");
    }
    let e = refused(&mut s, "feet.tif", &file(&[(4099, 9014)]), json!({}));
    assert!(e.contains("unit 9014"), "{e}");
    // A system of heights that is itself in feet needs no unit, and one of another is told, to be checked.
    for (code, by, words) in [(6360, foot, "in US survey feet"), (5702, foot, "in US survey feet"), (8228, 0.3048, "in feet")] {
        let r = import(&mut s, "feet.tif", &file(&[(4096, code)]), json!({}));
        assert!((r["top"][1].as_f64().unwrap() - 1.6e4 * by).abs() < 0.01, "{code}: {r}");
        assert!(notes(&r).contains(words) && notes(&r).contains(&format!("EPSG:{code}")), "{code}: {r}");
    }
    // The unit the file gives is the one that counts.
    assert_eq!(import(&mut s, "feet.tif", &file(&[(4096, 6360), (4099, 9001)]), json!({}))["top"][1], 16_000.0);
    let r = import(&mut s, "feet.tif", &file(&[(4096, 5703)]), json!({}));
    assert!(r["top"][1] == 16_000.0 && notes(&r).contains("check that EPSG:5703 is in metres"), "{r}");
    // Its map system may come from `crs`, and its keys' unit is held against that one too.
    let metres = Raster { tags: place.to_vec(), ..raster(3, 3) }.with(keys(&[(1024, 1), (3072, 32_767), (3076, 9001)])).file(tilted);
    let e = refused(&mut s, "feet.tif", &metres, json!({"crs": 2263}));
    assert!(e.contains("another unit") && e.contains("EPSG:2263"), "{e}");
}

// ---------- its heights ----------

/// Numbers that are hundredths of a metre above 120 m.
const SCALED: &str = "<Item name=\"SCALE\" sample=\"0\" role=\"scale\">0.01</Item>\
                      <Item name=\"OFFSET\" sample=\"0\" role=\"offset\">120</Item>";

#[test]
fn a_number_near_the_nodata_value_or_a_scaled_one_like_it_is_a_height() {
    let mut s = high(0.0);
    let one = |v: f64| move |c: usize, r: usize| if (c, r) == (4, 4) { v } else { 100.0 };
    let scaled = raster(9, 9).with(metadata(SCALED));
    // Five steps of a float from the mark: 20.00005 m, 100 m under the site.
    let r = import(&mut s, "near.tif", &scaled.clone().with(no_data("-10000")).file(one(-9_999.995_117_187_5)), json!({}));
    assert_eq!(r["grid"]["holes"], 0, "{r}");
    assert!((r["top"][0].as_f64().unwrap() + 99_999.95).abs() < 0.02, "{r}");
    let r = import(&mut s, "near.tif", &scaled.clone().with(no_data("-10000")).file(one(-10_000.0)), json!({}));
    assert_eq!(r["grid"]["holes"], 1, "{r}");
    // -9999 is no more than a habit of files whose numbers are metres as they are: of scaled ones it is 20.01 m, and told.
    let signed = Raster { kind: Kind::Signed, ..scaled.clone() };
    for file in [scaled.file(one(-9999.0)), signed.file(one(-9999.0))] {
        let r = import(&mut s, "near.tif", &file, json!({}));
        assert_eq!((&r["grid"]["holes"], &r["top"][0]), (&json!(0), &json!(-99_990.0)), "{r}");
        assert!(notes(&r).contains("-9999") && notes(&r).contains("taken as heights"), "{r}");
    }
}

#[test]
fn a_height_in_feet_like_the_habitual_mark_is_a_hole_only_when_the_file_says_so() {
    let mut s = high(0.0);
    let deep = |v: f64| move |c: usize, r: usize| if (c, r) == (4, 4) { v } else { 400.0 };
    for (codes, foot) in [((4099, 9002), 0.3048), ((4099, 9003), 1200.0 / 3937.0), ((4096, 6360), 1200.0 / 3937.0)] {
        let feet = raster(9, 9).with(keys(&[(1024, 1), (3072, 7791), codes]));
        // The mark itself, and a number next to it that an ASCII grid's would take in.
        for (v, told) in [(-9999.0, true), (-9_998.995_117_187_5, false)] {
            let r = import(&mut s, "deep.tif", &feet.clone().file(deep(v)), json!({}));
            assert_eq!(r["grid"]["holes"], 0, "{codes:?} {v}: {r}");
            assert!((r["top"][0].as_f64().unwrap() - (v * foot - 120.0) * 1e3).abs() < 0.02, "{codes:?} {v}: {r}");
            assert_eq!(notes(&r).contains("taken as heights"), told, "{codes:?} {v}: {r}");
        }
        let marked = feet.with(no_data("-9999"));
        for (v, holes) in [(-9999.0, 1), (-9_998.995_117_187_5, 0)] {
            let r = import(&mut s, "deep.tif", &marked.clone().file(deep(v)), json!({}));
            assert_eq!(r["grid"]["holes"], holes, "{codes:?} {v}: {r}");
            assert!(!notes(&r).contains("-9999"), "{codes:?} {v}: {r}");
        }
    }
}

#[test]
fn a_cell_without_a_height_is_a_hole_whatever_marks_it() {
    let gap = |mark: f64| move |c: usize, r: usize| if (c, r) == (4, 4) { mark } else { tilted(c, r) };
    let signed = Raster { kind: Kind::Signed, ..raster(9, 9) };
    let whole = |mark: f64| move |c: usize, r: usize| if (c, r) == (4, 4) { mark } else { 121.0 };
    for (file, unsaid) in [
        (raster(9, 9).with(no_data("-9999")).file(gap(-9999.0)), false),
        (raster(9, 9).with(no_data("nan")).file(gap(f64::NAN)), false),
        (raster(9, 9).with(no_data("-3.4028234663852886e+38")).file(gap(f64::from(f32::MIN))), false),
        // A float holds fewer digits than the text: the cell is the mark all the same.
        (raster(9, 9).with(no_data("-99.99")).file(gap(-99.99)), false),
        (raster(9, 9).with(no_data(" 0 ")).file(gap(0.0)), false),
        (signed.clone().with(no_data("-32768")).file(whole(-32_768.0)), false),
        // The format an ASCII grid has when neither says: that is told.
        (raster(9, 9).file(gap(-9999.0)), true),
        (signed.clone().file(whole(-9999.0)), true),
    ] {
        let mut s = high(0.0);
        let r = import(&mut s, "gap.tif", &file, json!({}));
        assert_eq!((&r["grid"]["holes"], &r["area_m2"], &r["grid"]["cells"]), (&json!(1), &json!(1500.0), &json!(80)), "{r}");
        assert_eq!((height(&mut s, &r, 20.0, 20.0), height(&mut s, &r, 17.0, 23.0)), (None, None), "{r}");
        assert!(ground(&s, &r).shape.points.iter().all(|p| p.z > -2001.0), "{r}");
        assert_eq!(notes(&r).contains("-9999"), unsaid, "{r}");
    }
    let mut s = high(0.0);
    // Zero is a height where nothing says it isn't.
    let r = import(&mut s, "gap.tif", &raster(9, 9).file(gap(0.0)), json!({}));
    assert_eq!((&r["grid"]["holes"], &r["top"][0]), (&json!(0), &json!(-120_000.0)), "{r}");
    // A mark it doesn't say is refused, with where it is and the value to give.
    for (file, words) in [
        (raster(9, 9).file(gap(f64::NAN)), "NaN"),
        (raster(9, 9).file(gap(f64::from(f32::MIN))), "-3.4028234663852886e38"),
        (signed.file(whole(-32_768.0)), "-32768"),
        (raster(9, 9).with(no_data("-9999")).file(gap(f64::INFINITY)), "inf"),
    ] {
        let e = refused(&mut s, "gap.tif", &file, json!({}));
        assert!(e.contains("row 5, column 5") && e.contains(words) && e.contains("NoData"), "{e}");
    }
    let e = refused(&mut s, "gap.tif", &raster(9, 9).with(no_data("none")).file(tilted), json!({}));
    assert!(e.contains("NoData") && e.contains("none"), "{e}");
    // A strip or a tile that isn't in the file is made of its NoData value: its cells are holes.
    let sparse = Raster { tiled: true, block: (16, 16), sparse: vec![0], ..raster(40, 40) };
    let r = import(&mut s, "sparse.tif", &sparse.clone().with(no_data("-9999")).file(|_, _| 121.0), json!({}));
    assert_eq!((&r["grid"]["cells"], &r["top"]), (&json!(1600 - 256), &json!([1000.0, 1000.0])), "{r}");
    assert!(notes(&r).contains("1 of the 9 tiles"), "{r}");
    // Without one it is made of zeros, as GDAL's description of sparse files has it, scaled as any number is; and that is told.
    let r = import(&mut s, "sparse.tif", &sparse.clone().file(|_, _| 121.0), json!({}));
    assert_eq!((&r["grid"]["cells"], &r["grid"]["holes"]), (&json!(1600), &json!(0)), "{r}");
    assert_eq!(r["top"], json!([-120_000.0, 1000.0]), "{r}");
    assert!(notes(&r).contains("1 of the 9 tiles") && notes(&r).contains("no NoData value"), "{r}");
    let r = import(&mut s, "sparse.tif", &sparse.with(metadata(SCALED)).file(|_, _| 100.0), json!({}));
    assert_eq!((&r["grid"]["cells"], &r["top"]), (&json!(1600), &json!([0.0, 1000.0])), "{r}");
    // One it says only the place or only the length of is damaged, not left out.
    let whole = Raster { block: (0, 1), ..raster(5, 5) };
    for (tag, words) in [(273, "how long it is but not where"), (279, "where it is but not how long")] {
        let mut values: Vec<u32> = if tag == 273 { (0..5).map(|n| 8 + 20 * n).collect() } else { vec![20; 5] };
        assert_eq!(import(&mut s, "half.tif", &whole.clone().with((tag, Long(values.clone()))).file(tilted), json!({}))["points"], 25);
        values[2] = 0;
        let e = refused(&mut s, "half.tif", &whole.clone().with((tag, Long(values))).file(tilted), json!({}));
        assert!(e.contains("strip 3 of 5") && e.contains(words), "{e}");
    }
}

#[test]
fn a_scale_an_offset_and_a_unit_of_the_heights_are_applied_or_refused() {
    let mut s = high(0.0);
    // Centimetres above 100 m, as a raster of whole numbers has them: 120.5 to 122.5 m.
    let cm = Raster { kind: Kind::Signed, ..raster(5, 5) };
    let z = |c: usize, r: usize| if (c, r) == (2, 2) { -1.0 } else { 2050.0 + 50.0 * c as f64 };
    let scaled =
        "<Item name=\"SCALE\" sample=\"0\" role=\"scale\">0.01</Item><Item name=\"OFFSET\" sample=\"0\" role=\"offset\">100</Item>";
    let r = import(&mut s, "scaled.tif", &cm.clone().with(metadata(scaled)).with(no_data("-1")).file(z), json!({}));
    assert_eq!((&r["top"], &r["grid"]["holes"]), (&json!([500.0, 2500.0]), &json!(1)), "{r}");
    assert!(notes(&r).contains("times 0.01 plus 100"), "{r}");
    assert_eq!(r["heights"], "turned to metres from the file's; reference unverified");
    // What is of another band, or no scale, changes nothing.
    let idle = "<Item name=\"AREA\">x</Item><Item name=\"S\" sample=\"1\" role=\"scale\">7</Item>\
                <Item name=\"U\" sample=\"0\" role=\"unittype\">metre</Item>";
    let r = import(&mut s, "scaled.tif", &raster(5, 5).with(metadata(idle)).file(tilted), json!({}));
    assert_eq!((&r["top"], &r["notes"]), (&json!([-2000.0, 1000.0]), &json!([])), "{r}");
    assert_eq!(r["heights"], "as in the file; reference unverified");
    // Its text may be escaped, and what is inside something else isn't a word of it.
    let nested =
        "<Item name=\"U\" role=\"&#117;nittype\">&#109;<b>ft</b></Item><Item role=\"scale\"><![CDATA[2]]></Item><Item role=\"offset\"/>";
    let e = refused(&mut s, "scaled.tif", &raster(5, 5).with(metadata(nested)).file(tilted), json!({}));
    assert!(e.contains("no number"), "{e}");
    let nested = nested.replace("<Item role=\"offset\"/>", "<Item/>");
    let r = import(&mut s, "scaled.tif", &raster(5, 5).with(metadata(&nested)).file(|_, _| 61.0), json!({}));
    assert_eq!(r["top"], json!([2000.0, 2000.0]), "{r}");
    let item = |role: &str, v: &str| metadata(&format!("<Item name=\"X\" sample=\"0\" role=\"{role}\">{v}</Item>"));
    for (tag, words) in [
        (item("scale", "0"), "by 0"),
        (item("scale", "nan"), "no number"),
        (item("offset", "1,5"), "no number"),
        (item("unittype", "ft"), "`ft`"),
        ((42_112, Text("<GDALMetadata><Item".into())), "can't be read"),
        ((42_112, Text("<GDALMetadata><Item role=\"scale\">2</Item>".into())), "can't be read"),
        ((42_112, Text("<GDALMetadata><Item role=\"scale\">2</GDALMetadata>".into())), "can't be read"),
        ((42_112, Text("<!DOCTYPE x [<!ENTITY a \"b\">]><x>&a;</x>".into())), "can't be read"),
    ] {
        let e = refused(&mut s, "scaled.tif", &raster(5, 5).with(tag).file(tilted), json!({}));
        assert!(e.contains(words), "{words}: {e}");
    }
    // The metadata and the keys that say two units; feet by the keys with a text for them.
    let feet = |unit: u16, text: &str| {
        let codes = [(1024, 1), (3072, 7791), (4099, unit)];
        raster(5, 5).with(keys(&codes)).with(item("unittype", text)).file(|_, _| 400.0)
    };
    let e = refused(&mut s, "scaled.tif", &feet(9001, "ft"), json!({}));
    assert!(e.contains("different units"), "{e}");
    // 400 ft are 121.92 m; US survey feet make them 0.2 mm more.
    for (unit, text) in
        [(9002, "foot"), (9002, " FT "), (9002, "international foot"), (9003, "feet"), (9003, "US survey foot"), (9003, "ftUS")]
    {
        let r = import(&mut s, "scaled.tif", &feet(unit, text), json!({}));
        let top = r["top"][0].as_f64().unwrap();
        assert!((top - 1920.0).abs() < 1.0, "{unit} {text}: {r}");
    }
    // Another unit, one of the other foot, and a word that isn't known, are no agreement.
    for (unit, text) in [(9002, "cm"), (9003, "cm"), (9002, "US survey foot"), (9003, "international foot"), (9002, "fathom"), (9002, "m")]
    {
        let e = refused(&mut s, "scaled.tif", &feet(unit, text), json!({}));
        assert!(e.contains("different units") && e.contains(text), "{unit} {text}: {e}");
    }
    // Nor with a system of heights that is in feet itself.
    let system = raster(5, 5).with(keys(&[(1024, 1), (3072, 7791), (4096, 6360)])).with(item("unittype", "cm")).file(|_, _| 400.0);
    let e = refused(&mut s, "scaled.tif", &system, json!({}));
    assert!(e.contains("different units"), "{e}");
    // A .prj beside it that gives the heights another unit than they are read in is told.
    let vertical = "VERT_CS[\"Heights\",VERT_DATUM[\"Heights\",2005],UNIT[\"foot\",0.3048],AXIS[\"Up\",UP]]";
    write("geotiff", "up.prj", format!("COMPD_CS[\"Both\",{},{vertical}]", crate::crs::wkt(7791).unwrap()));
    let r = import(&mut s, "up.tif", &raster(5, 5).file(tilted), json!({}));
    assert!(notes(&r).contains("read as metres") && notes(&r).contains(".prj"), "{r}");
    assert!(!notes(&import(&mut s, "up.tif", &feet(9002, "foot"), json!({}))).contains(".prj"));
}

// ---------- what isn't read ----------

#[test]
fn what_a_geotiff_has_that_isn_t_read_is_refused_by_name() {
    let mut s = high(0.0);
    let short = |tag: u16, v: u16| raster(5, 5).with((tag, Short(vec![v]))).file(tilted);
    let mut bands = raster(5, 5).with((277, Short(vec![3])));
    bands.tags.push((258, Short(vec![32; 3])));
    for (file, words) in [
        (bands.file(tilted), "3 bands"),
        (short(259, 7), "JPEG compression"),
        (short(259, 34_887), "LERC compression"),
        (short(259, 50_000), "Zstandard compression"),
        (short(259, 32_773), "PackBits compression"),
        (short(259, 4242), "compression 4242"),
        (short(258, 64), "64-bit floating point"),
        (short(258, 16), "16-bit floating point"),
        (short(339, 2), "32-bit whole numbers"),
        (short(339, 4), "no known kind"),
        (raster(5, 5).with((258, Short(vec![8]))).with((339, Short(vec![1]))).file(tilted), "8-bit whole numbers"),
        (short(262, 2), "colours"),
        (short(262, 0), "WhiteIsZero"),
        (short(266, 2), "FillOrder"),
        (short(274, 3), "Orientation 3"),
        (short(317, 9), "predictor 9"),
        // Programs differ on whether it was applied: the numbers can't be told.
        (short(317, 2), "predictor 2 on uncompressed"),
        (Raster { predictor: 3, ..raster(5, 5) }.file(tilted), "predictor 3 on uncompressed"),
        (Raster { kind: Kind::Signed, ..raster(5, 5) }.with((317, Short(vec![3]))).file(tilted), "predictor 3"),
        (short(254, 1), "smaller copy"),
        (short(254, 4), "a mask"),
        (raster(1, 5).file(tilted), "2 of each"),
        (Raster { without: vec![262], ..raster(5, 5) }.file(tilted), "what its numbers are"),
        (Raster { without: vec![279], ..raster(5, 5) }.file(tilted), "strips or its tiles"),
    ] {
        let e = refused(&mut s, "kind.tif", &file, json!({}));
        assert!(e.contains(words), "{words}: {e}");
    }
}

#[test]
fn overviews_are_passed_over_other_images_told_and_a_mask_refused() {
    let mut s = high(0.0);
    let small = |kind: u32| raster(3, 3).with((254, Long(vec![kind])));
    let own = raster(9, 9);
    let r = import(&mut s, "views.tif", &own.file_of(&tilted, &[small(1), small(1)]).0, json!({}));
    assert_eq!((&r["points"], &r["notes"]), (&json!(81), &json!([])), "{r}");
    let r = import(&mut s, "views.tif", &own.file_of(&tilted, &[small(1), small(0)]).0, json!({}));
    assert!(r["points"] == 81 && notes(&r).contains("1 more image"), "{r}");
    let e = refused(&mut s, "views.tif", &own.file_of(&tilted, &[small(1), small(4)]).0, json!({}));
    assert!(e.contains("mask") && e.contains("NoData"), "{e}");
    // Images inside its own, which could be a mask, aren't looked at: told, not passed over.
    let e = refused(&mut s, "views.tif", &own.clone().with((330, Long(vec![8]))).file(tilted), json!({}));
    assert!(e.contains("SubIFDs") && e.contains("mask"), "{e}");
    // One whose directory is past the end of the file: the raster is whole all the same, and it is told.
    let (mut file, next) = own.file_of(&tilted, &[]);
    file[next[1]..next[1] + 4].copy_from_slice(&4_000_000u32.to_le_bytes());
    let r = import(&mut s, "views.tif", &file, json!({}));
    assert!(r["points"] == 81 && notes(&r).contains("can't be read"), "{r}");
}

// ---------- large and hostile ones ----------

#[test]
fn only_the_tiles_a_boundary_lies_on_are_read() {
    let mut s = high(0.0);
    let n = 3000;
    let how = Raster { tiled: true, block: (256, 256), packing: 8, predictor: 3, ..raster(n, n) };
    let mut file = how.file(eighths);
    // Every tile but those of the clip damaged: the first bytes of each are no Deflate's.
    let block = |c: usize, r: usize| (n - 1 - r) / 256 * n.div_ceil(256) + c / 256;
    let wanted = [block(1240, 1180), block(1320, 1180), block(1240, 1260), block(1320, 1260)];
    assert!(wanted.iter().collect::<std::collections::BTreeSet<_>>().len() == 4);
    let mut at = 8;
    for (i, b) in how.blocks(&eighths).iter().enumerate() {
        if !wanted.contains(&i) {
            file[at..at + 4].fill(0xFF);
        }
        at += b.len();
    }
    let ring = json!([[6_200_000, 5_900_000], [6_600_000, 5_900_000], [6_600_000, 6_300_000], [6_200_000, 6_300_000]]);
    let r = import(&mut s, "large.tif", &file, json!({"boundary": ring}));
    assert_eq!((&r["grid"]["columns"], &r["area_m2"], &r["grid"]["cells"]), (&json!(n), &json!(160_000.0), &json!(81 * 81)), "{r}");
    for (c, k) in [(1240, 1180), (1320, 1180), (1279, 1207), (1280, 1208)] {
        assert!(near(height(&mut s, &r, c as f64 * 5.0, k as f64 * 5.0), eighths(c, k)), "{c} {k}");
    }
    let e = refused(&mut s, "large.tif", &file, json!({"boundary": [[0, 0], [900_000, 0], [900_000, 900_000], [0, 900_000]]}));
    assert!(e.contains("tile") && e.contains("damaged"), "{e}");
    // The whole of it is wider than ground may be, which is said before any tile is read.
    let e = refused(&mut s, "large.tif", &file, json!({}));
    assert!(e.contains("km across") && e.contains("`boundary`"), "{e}");
}

#[test]
fn hostile_geotiffs_never_panic_and_take_no_more_than_their_caps() {
    let mut s = high(0.0);
    let long = |tag: u16, v: u32| (tag, Long(vec![v]));
    let sized = |c: u32, r: u32| raster(5, 5).with(long(256, c)).with(long(257, r));
    let tiled = |w: u32, h: u32| Raster { tiled: true, block: (16, 16), ..raster(5, 5) }.with(long(322, w)).with(long(323, h));
    let start = std::time::Instant::now();
    for (file, words) in [
        (sized(u32::MAX, u32::MAX).file(tilted), "smaller tiles"),
        (sized(2, u32::MAX).with(long(278, 1)).file(tilted), "in 4294967295 strips"),
        (sized(5, u32::MAX).with(long(278, u32::MAX)).file(tilted), "smaller tiles"),
        (sized(5, 500).file(tilted), "lists 2"),
        (tiled(u32::MAX, u32::MAX).file(tilted), "smaller tiles"),
        (tiled(0, 16).file(tilted), "0 by 16"),
        (tiled(1, 1).with(long(256, 1 << 20)).with(long(257, 1 << 20)).file(tilted), "tiles"),
        (raster(5, 5).with(long(278, 0)).file(tilted), "5 by 0"),
        // More of a strip than the file has, and less of it than the raster says.
        (raster(5, 5).with((279, Long(vec![u32::MAX, 40]))).with(long(278, 3)).file(tilted), "at most"),
        (raster(5, 5).with((279, Long(vec![7, 40]))).file(tilted), "strip 1 of 2"),
        (raster(5, 5).with((273, Long(vec![u32::MAX - 9, 40]))).file(tilted), "strip 1 of 2"),
        (raster(5, 5).with((338, Short(vec![0; 60_000]))).file(tilted), "tag 338"),
        (raster(5, 5).with((284, Short(vec![1; 60_000]))).file(tilted), "tag 284"),
        (raster(5, 5).with((34_735, Short(vec![1; 60_000]))).file(tilted), "tag 34735"),
        (raster(5, 5).with((34_735, Short(vec![1, 1, 0, 9, 1024, 0, 1, 1]))).file(tilted), "geo keys are damaged"),
        (raster(5, 5).with((34_735, Short(vec![1, 1]))).file(tilted), "geo keys are damaged"),
        (raster(5, 5).with((34_735, Short(vec![1, 1, 0, 1, 3077, 34_736, 1, 9]))).file(tilted), "34736"),
        (raster(5, 5).with((33_922, Double(vec![0.0; 60_000]))).file(tilted), "tag 33922"),
        (raster(5, 5).with((33_550, Text("5 5 0".into()))).file(tilted), "tag 33550"),
        (raster(5, 5).with((42_112, Text("x".repeat(2 << 20)))).file(tilted), "tag 42112"),
        (raster(5, 5).with((42_113, Text("9".repeat(100)))).file(tilted), "tag 42113"),
        (raster(5, 5).with((256, Long(vec![5, 5]))).file(tilted), "tag 256"),
    ] {
        let e = refused(&mut s, "hostile.tif", &file, json!({}));
        assert!(e.contains(words), "{words}: {e}");
    }
    // An entry of a type BigTIFF doesn't have, among the others or after them: how the rest is read can't be told.
    for tag in [300, 65_000] {
        let odd = |big: bool| Raster { big, ..raster(5, 5) }.with((tag, Odd(99))).file(tilted);
        let e = refused(&mut s, "odd.tif", &odd(true), json!({}));
        assert!(e.contains(&format!("tag {tag} ")) && e.contains("type 99"), "{e}");
        assert_eq!(import(&mut s, "odd.tif", &odd(false), json!({}))["points"], 25);
    }
    // Directories that lead back: to the first, to themselves, to the one before.
    let (file, next) = raster(5, 5).file_of(&tilted, &[raster(3, 3).with(long(254, 1)), raster(3, 3).with(long(254, 1))]);
    let at = |n: usize| u32::from_le_bytes(file[next[n]..next[n] + 4].try_into().unwrap());
    for (from, to) in [(3, 0), (3, 1), (3, 2), (1, 0), (2, 1)] {
        let (to, mut looped) = (at(to), file.clone());
        looped[next[from]..next[from] + 4].copy_from_slice(&to.to_le_bytes());
        let e = refused(&mut s, "loop.tif", &looped, json!({}));
        assert!(e.contains("lead back"), "{e}");
    }
    // A strip that unpacks to far more than its cells, and one of nothing but empty blocks, over and over by every strip.
    let many = |place: usize, long: usize| {
        let tags = [(273, Long(vec![place as u32; 2000])), (279, Long(vec![long as u32; 2000]))];
        Raster { packing: 8, block: (0, 1), tags: tags.to_vec(), ..raster(5, 2000) }.file(|_, _| 121.0)
    };
    let end = many(0, 0).len();
    let heights: Vec<u8> = vec![121.0f32.to_le_bytes(); 8 << 20].concat();
    let idle = [vec![0x78, 0x01], [0u8, 0, 0, 0xFF, 0xFF].repeat(1 << 20)].concat();
    let all = [deflate(&heights), idle];
    assert_eq!(import(&mut s, "bomb.tif", &[many(end, all[0].len()), all[0].clone()].concat(), json!({}))["top"], json!([1000.0, 1000.0]));
    for (long, words) in [(all[1].len(), "at most"), (100, "strip 1 of 2000")] {
        let e = refused(&mut s, "bomb.tif", &[many(end, long), all[1].clone()].concat(), json!({}));
        assert!(e.contains(words), "{e}");
    }
    // Cut at any byte, or with any byte changed, it is refused or read, and never more than that.
    for how in [
        Raster { packing: 5, predictor: 3, ..raster(5, 5) },
        Raster { tiled: true, block: (16, 16), packing: 8, predictor: 2, big: true, little: false, ..raster(5, 5) },
    ] {
        let file = how.with(no_data("-9999")).file(tilted);
        for n in 0..file.len() {
            let mut turned = file.clone();
            turned[n] ^= 0xFF;
            for bytes in [&file[..n], &turned] {
                // Clipped, so a size that is wrong costs no more than what is kept of it.
                let ring = json!([[0, 0], [20_000, 0], [20_000, 20_000], [0, 20_000]]);
                let p = json!({"file": write("geotiff", "cut.tif", bytes), "boundary": ring});
                if let Err(e) = s.execute("toposolid_import", &p) {
                    assert!(!e.contains("internal error"), "{n}: {e}");
                }
            }
        }
    }
    assert!(start.elapsed().as_secs() < 90, "{:?}", start.elapsed());
}

/// Names inside names, and very many of one element: a reader that holds each against all the others takes minutes.
#[test]
fn a_geotiff_s_metadata_is_read_in_no_more_than_its_length() {
    let mut s = high(0.0);
    let nested = (0..3000).map(|n| format!("<b xmlns:n{n}=\"u{n}\">")).collect::<String>() + "</b>".repeat(3000).as_str();
    let wide = format!("<b {}/>", (0..40_000).map(|n| format!("a{n}=\"\" ")).collect::<String>());
    for text in [nested, wide] {
        let (file, from) = (raster(5, 5).with(metadata(&text)).file(tilted), std::time::Instant::now());
        assert_eq!(import(&mut s, "words.tif", &file, json!({}))["points"], 25);
        assert!(from.elapsed().as_secs() < 5, "{:?}", from.elapsed());
    }
}
