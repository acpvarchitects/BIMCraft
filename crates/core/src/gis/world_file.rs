//! A picture's world file: six numbers, a line each, that say where its pixels lie on a map. Read from ESRI's published
//! description of the format: how wide a pixel is, the two turns (down a column, along a row), how tall it is, below zero since
//! rows run south, and the east and north of the **centre** of the upper left pixel. They are in the map system's unit; the file
//! doesn't say which system that is. A picture placed holds its middle and its width and no angle, so only an upright one of
//! square pixels, on a site that isn't turned, can lie true ([`WorldFile::place`]).

use crate::geom::P2;
use crate::model::{Georeference, MAX_IMAGE_WIDTH, MAX_MAP};

/// The most of a world file that is read, bytes: one of six lines takes a few hundred.
pub const MAX_FILE: u64 = 1 << 12;
/// How far a corner may lie from where the world file has it before the picture is refused, in pixels: what is under it is the
/// rounding of whoever wrote the file.
const SLACK: f64 = 0.1;

/// The extensions a world file has beside a picture with extension `ext`, in small letters: none for one of another kind.
pub fn extensions(ext: &str) -> &'static [&'static str] {
    match ext {
        "png" => &["pgw", "pngw", "wld"],
        "jpg" | "jpeg" => &["jgw", "jpgw", "jpegw", "wld"],
        _ => &[],
    }
}

/// What a world file says, in the map system's unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldFile {
    /// A pixel's width, and its height where rows run south: below zero, the picture is mirrored.
    pixel: [f64; 2],
    /// How far a row goes north for each column, and a column east for each row.
    turn: [f64; 2],
    /// The east and north of the middle of the upper left pixel.
    first: [f64; 2],
}

/// Where a picture lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Its middle, its width, and its lower left and upper right corners, in the project, mm.
    pub at: P2,
    pub width: f64,
    pub extents: [P2; 2],
    /// Those corners on the map, in its system's unit.
    pub on_map: [P2; 2],
    /// The columns at its right and the rows at its foot that halving it left out, pixels of its file.
    pub cut: [usize; 2],
}

/// The world file `bytes` are, or what is wrong with it, never quoting it: words to follow its name.
pub fn read(bytes: &[u8]) -> Result<WorldFile, String> {
    let six = "isn't a world file, which is six lines of one number each";
    let text = std::str::from_utf8(bytes).map_err(|_| six)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).trim_end();
    let mut n = [0.0; 6];
    if bytes.len() as u64 > MAX_FILE || text.lines().count() != n.len() {
        return Err(six.into());
    }
    for (i, (line, to)) in text.lines().zip(&mut n).enumerate() {
        let number = line.trim().parse().ok().filter(|v: &f64| v.is_finite());
        *to = number.ok_or_else(|| format!("{six}: line {} isn't a number, with a point for its decimals", i + 1))?;
    }
    let [across, row, column, down, x, y] = n;
    Ok(WorldFile { pixel: [across, -down], turn: [row, column], first: [x, y] })
}

impl WorldFile {
    /// Where a picture of `file` pixels, kept as `held` once halved to fit, lies on `site`, whose map system's unit is `unit`
    /// metres; or why it can't lie true. `name` is the world file's.
    ///
    /// Halving drops a last odd column or row, so what is kept is a whole number of the file's pixels to each of its own, and
    /// lies true whatever was dropped.
    pub fn place(&self, name: &str, file: [usize; 2], held: [usize; 2], site: &Georeference, unit: f64) -> Result<Place, String> {
        let (w, h) = (file[0] as f64, file[1] as f64);
        let [across, down] = self.pixel;
        let again = "save it again upright, with square pixels, in a GIS program";
        // How many pixels the far corner is moved by.
        let turned = self.turn.iter().fold(0.0, |a: f64, t| a.max(t.abs())) * w.max(h);
        if turned > SLACK * across.abs().min(down.abs()) {
            return Err(format!("{name} turns the picture, and a picture placed holds no angle: {again}"));
        }
        if across < 0.0 || down < 0.0 {
            return Err(format!("{name} mirrors the picture, its columns running west or its rows north: {again}"));
        }
        // Under a nanometre there is no telling one pixel from the next.
        if across.min(down) * unit < 1e-9 {
            return Err(format!("{name} gives its pixels no size"));
        }
        if (across - down).abs() * w.max(h) > SLACK * across.min(down) {
            return Err(format!("{name} gives pixels {across:?} wide and {down:?} tall, and a picture placed has square ones: {again}"));
        }
        let angle = site.rotation.to_radians();
        if angle.cos() < 0.0 || angle.sin().abs() * w.max(h) > SLACK {
            return Err(format!(
                "the project is turned {} degrees from its map, and a picture placed holds no angle: it can lie true only in a project \
                 whose site isn't turned (`location`)",
                site.rotation
            ));
        }
        let mut times = 1;
        while file[0] / times > held[0] || file[1] / times > held[1] {
            times *= 2;
        }
        if [file[0] / times, file[1] / times] != held {
            return Err(format!(
                "it is {} by {} px, too thin to be halved to fit and stay true: clip it to the site first",
                file[0], file[1]
            ));
        }
        let kept = held.map(|n| n * times);
        let size = [kept[0] as f64 * across, kept[1] as f64 * down];
        let metres = size[0].max(size[1]) * unit;
        if metres * 1000.0 / site.scale > MAX_IMAGE_WIDTH {
            return Err(format!(
                "by {name} it is more than {} km across, the most a picture placed may be: clip it to the site in a GIS program first",
                MAX_IMAGE_WIDTH / 1e6
            ));
        }
        // The upper left corner is half a pixel out from the middle of the pixel there.
        let (west, north) = (self.first[0] - across / 2.0, self.first[1] + down / 2.0);
        if west.abs().max(north.abs()) * unit * 1000.0 > MAX_MAP {
            return Err(format!("{name} puts it past what a map reaches"));
        }
        let on_map = [P2(west, north - size[1]), P2(west + size[0], north)];
        super::reaches(site, on_map.map(|p| p * unit))?;
        let place = |p: P2| {
            let [x, y, _] = site.to_internal([p.0 * unit * 1000.0, p.1 * unit * 1000.0, 0.0]);
            P2(x, y)
        };
        let extents = on_map.map(place);
        let at = (extents[0] + extents[1]) * 0.5;
        Ok(Place { at, width: size[0] * unit * 1000.0 / site.scale, extents, on_map, cut: [file[0] - kept[0], file[1] - kept[1]] })
    }
}
