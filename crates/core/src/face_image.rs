//! A linked photograph rectified on its host's face chart.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::face::FaceId;
use crate::geom::P2;
use crate::model::{Guid, Model};
use crate::texture::{self, Picture};

mod split;
pub(crate) use split::split_wall;
mod transform;
pub use transform::{Transform, fit};

#[cfg(test)]
mod tests;

pub(crate) const DEFAULT_OPACITY: f64 = 0.5;

const fn default_opacity() -> f64 {
    DEFAULT_OPACITY
}

/// One correspondence between original image pixels (Y down) and stored face coordinates (Y up).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub pixel: P2,
    pub uv: P2,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceImage {
    pub host: Guid,
    pub face: FaceId,
    pub path: String,
    #[serde(deserialize_with = "controls")]
    pub controls: Vec<Control>,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    #[serde(skip)]
    pub picture: Option<Picture>,
}

/// Keep the same four-point cap when reading a file as when reading a command.
pub(crate) fn controls<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Control>, D::Error> {
    use serde::de::{Error, IgnoredAny, SeqAccess, Visitor};

    struct Controls;
    impl<'de> Visitor<'de> for Controls {
        type Value = Vec<Control>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("two to four reference pairs with `pixel` and `uv` points")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            for _ in 0..4 {
                let Some(control) = seq.next_element()? else {
                    return if out.len() >= 2 { Ok(out) } else { Err(A::Error::custom("a face image needs two to four reference pairs")) };
                };
                out.push(control);
            }
            if seq.next_element::<IgnoredAny>()?.is_some() {
                return Err(A::Error::custom("a face image needs two to four reference pairs"));
            }
            Ok(out)
        }
    }

    d.deserialize_seq(Controls)
}

impl FaceImage {
    /// A link or face that cannot currently be resolved remains available to edit.
    pub fn conflict(&self, m: &Model) -> Option<String> {
        if m.face_chart(self.host, self.face).is_none() {
            return Some(format!("its host {} has no {} face now", m.shown(self.host), self.face.name()));
        }
        self.picture.is_none().then(|| "the linked photo is unavailable".into())
    }

    /// Read and validate a sidecar against the stored calibration. Keep the link if the file is unavailable.
    pub fn attach(&mut self, project: &Path) -> Result<(), String> {
        self.picture = None;
        let transform = fit(&self.controls)?;
        let picture = load(project, &self.path)?;
        self.store_picture(&transform, picture)
    }

    /// Use an already decoded sidecar while checking this element's own calibration.
    pub(crate) fn set_picture(&mut self, picture: Picture) -> Result<(), String> {
        self.store_picture(&fit(&self.controls)?, picture)
    }

    fn store_picture(&mut self, transform: &Transform, picture: Picture) -> Result<(), String> {
        check_picture(transform, &self.controls, &picture)?;
        self.picture = Some(picture);
        Ok(())
    }

    /// Follow a host's chart map. Preserve the existing pixels, adding a third reference if the new fit needs affine freedom.
    pub fn map(&mut self, f: impl Fn(P2) -> P2) {
        let extra = if let [a, b] = self.controls.as_slice() {
            let bounds = self.picture.as_ref().map(Picture::size);
            let pixel = off_axis(a.pixel, b.pixel, bounds);
            fit(&self.controls).ok().and_then(|t| t.uv(pixel)).map(|uv| Control { pixel, uv: f(uv) })
        } else {
            None
        };
        for control in &mut self.controls {
            control.uv = f(control.uv);
        }
        if let Some(extra) = extra
            && let Some(predicted) = fit(&self.controls).ok().and_then(|t| t.uv(extra.pixel))
        {
            let error = predicted.dist(extra.uv);
            let rounding = predicted.length().max(extra.uv.length()) * (64.0 * f64::EPSILON);
            if error > rounding.max(1e-9) {
                self.controls.push(extra);
            }
        }
    }
}

/// An off-axis pixel near the pair, within the available image. With no photo, use only pixels that
/// could fit any image containing the original pair.
fn off_axis(a: P2, b: P2, bounds: Option<(usize, usize)>) -> P2 {
    let side = (a.0 - b.0).abs().max((a.1 - b.1).abs());
    let (w, h) = bounds.map_or((a.0.max(b.0).max(1.0), a.1.max(b.1).max(1.0)), |(w, h)| (w as f64, h as f64));
    let (left, right) = ((a.0 - side).max(0.0), (a.0 + side).min(w));
    let (top, bottom) = ((a.1 - side).max(0.0), (a.1 + side).min(h));
    [P2(left, top), P2(left, bottom), P2(right, top), P2(right, bottom)]
        .into_iter()
        .max_by(|p, q| (b - a).cross(*p - a).abs().total_cmp(&(b - a).cross(*q - a).abs()))
        .unwrap_or(a)
}

const PATH_ERROR: &str = "the photo needs a relative path inside the project folder (for example `photos/wall.jpg`)";

/// Validate the stored element without touching the filesystem. Host geometry and links can become unavailable.
pub fn check(m: &Model, who: &str, a: &FaceImage) -> Result<(), String> {
    let validate = || {
        let host = m.elements.get(a.host).ok_or_else(|| format!("its host {} is missing", m.shown(a.host)))?;
        if !a.face.of(host.category()) {
            return Err(format!("a {} has no {} face", host.category(), a.face.name()));
        }
        if !crate::survey_area::photo_path(&a.path) {
            return Err(PATH_ERROR.into());
        }
        if !(0.0..=1.0).contains(&a.opacity) {
            return Err("opacity must be between 0 and 1".into());
        }
        let transform = fit(&a.controls)?;
        if let Some(picture) = &a.picture {
            check_picture(&transform, &a.controls, picture)?;
        }
        Ok(())
    };
    validate().map_err(|e: String| format!("{who}: {e}"))
}

fn check_picture(transform: &Transform, controls: &[Control], picture: &Picture) -> Result<(), String> {
    let (w, h) = picture.size();
    let (w, h) = (w as f64, h as f64);
    if controls.iter().any(|c| c.pixel.0 > w || c.pixel.1 > h) {
        return Err(format!("reference pixels must lie inside the {w} by {h} px photo"));
    }
    // The homogeneous divisor is linear in pixel coordinates. It has positive sign at the first
    // reference, and must stay positive at every corner for a single projection of the photo.
    if [P2(0.0, 0.0), P2(w, 0.0), P2(w, h), P2(0.0, h)].into_iter().any(|p| transform.uv(p).is_none()) {
        return Err("the perspective mapping crosses infinity within the photo; move the reference points".into());
    }
    Ok(())
}

/// Load a bounded PNG or JPEG sidecar from a path within the project folder, at its original resolution.
pub fn load(project: &Path, relative: &str) -> Result<Picture, String> {
    if !crate::survey_area::photo_path(relative) {
        return Err(PATH_ERROR.into());
    }
    let io = |error: std::io::Error| format!("cannot read photo `{relative}`: {error}");
    let parent = project.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let folder = fs::canonicalize(parent).map_err(io)?;
    let local: PathBuf = relative.split(['/', '\\']).collect();
    let path = fs::canonicalize(folder.join(local)).map_err(io)?;
    let relative_path = path.strip_prefix(&folder).map_err(|_| PATH_ERROR)?;
    if !fs::metadata(&path).map_err(io)?.is_file() {
        return Err("the photo must be a regular file".into());
    }
    let file = open_photo(&folder, relative_path).map_err(io)?;
    let metadata = file.metadata().map_err(io)?;
    let size = metadata.len();
    if !metadata.is_file() || size > texture::MAX_BYTES as u64 {
        return Err(format!("the photo must be a regular file of at most {} bytes", texture::MAX_BYTES));
    }
    let budget = crate::memory::Budget::start(size, 2)?;
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(size + 1).read_to_end(&mut bytes).map_err(io)?;
    if bytes.len() as u64 != size {
        return Err("the photo changed while it was being read".into());
    }
    if let Some(budget) = budget {
        budget.check()?;
    }
    Picture::from_link(relative, bytes).map_err(|error| format!("cannot read photo `{relative}`: {error}"))
}

/// Open the resolved path by directory handle so replacing a directory with a symlink during the
/// read cannot redirect it. Non-blocking open also lets us refuse a regular file replaced by a FIFO.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn open_photo(folder: &Path, relative: &Path) -> std::io::Result<File> {
    use rustix::fs::{Mode, OFlags, open, openat};
    use std::path::Component;

    let no_links = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let directory = no_links | OFlags::DIRECTORY;
    let mut current = open("/", directory, Mode::empty())?;
    for part in folder.components() {
        if let Component::Normal(name) = part {
            current = openat(&current, name, directory, Mode::empty())?;
        }
    }
    let mut parts = relative.components().peekable();
    while let Some(part) = parts.next() {
        let flags = if parts.peek().is_some() { directory } else { no_links };
        current = openat(&current, part.as_os_str(), flags, Mode::empty())?;
    }
    Ok(File::from(current))
}

#[cfg(windows)]
fn open_photo(folder: &Path, relative: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::Component;

    const FILE_SHARE_READ: u32 = 1;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

    // Keep each directory open without write or delete sharing until the photo is open. An
    // ancestor cannot be replaced with a reparse point between checking it and opening its child.
    let path = folder.join(relative);
    let mut parts = path.components().peekable();
    let mut current = PathBuf::new();
    let mut directories = Vec::new();
    while let Some(part) = parts.next() {
        current.push(part);
        if !matches!(part, Component::Normal(_)) {
            continue;
        }
        let file = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(&current)?;
        let metadata = file.metadata()?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, PATH_ERROR));
        }
        if parts.peek().is_none() {
            return Ok(file);
        }
        directories.push(file);
    }
    Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, PATH_ERROR))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn open_photo(folder: &Path, relative: &Path) -> std::io::Result<File> {
    let path = folder.join(relative);
    let file = File::open(&path)?;
    if fs::canonicalize(&path)? != path {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, PATH_ERROR));
    }
    Ok(file)
}
