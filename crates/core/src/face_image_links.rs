//! Resolve photo sidecars only when the project has a location. Several faces may use the same picture.
use crate::engine::Session;
use crate::face_image::{self, FaceImage};
use crate::model::{Element, Id, Model};
use crate::texture::{MAX_IMAGES, Picture};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

/// Bound resident photo data even without an installed memory meter. The per-file loader separately
/// limits compressed input, decoded pixels and temporary decoder allocations.
const MAX_PHOTO_BYTES: usize = 256 << 20;

/// Failed paths need no decoded space. They still count toward the automatic I/O budget.
const MAX_READS: usize = MAX_IMAGES * 4;

fn key(path: &str) -> String {
    path.split(['/', '\\']).filter(|part| *part != ".").collect::<Vec<_>>().join("/")
}

fn photos(model: &Model) -> impl Iterator<Item = (Id, &FaceImage)> {
    model.rare("faceimage").into_iter().filter_map(|id| match model.elements.get(id) {
        Some(Element::FaceImage(a)) => Some((id, a)),
        _ => None,
    })
}

fn bytes(picture: &Picture) -> usize {
    let (w, h) = picture.size();
    // Three RGB bytes per pixel, at most twice as many pixels including mip levels on narrow images.
    picture.file().len() + w * h * 6
}

fn load_within(project: &Path, path: &str, room: usize) -> Result<Picture, String> {
    let picture = face_image::load(project, path)?;
    if bytes(&picture) > room {
        return Err(format!("linked photos would exceed the {} MiB memory limit", MAX_PHOTO_BYTES >> 20));
    }
    Ok(picture)
}

/// Load an explicitly chosen path, sharing a working resolution in this project wherever possible.
pub(crate) fn for_command<'a>(
    project: &Path,
    model: &'a Model,
    history: impl Iterator<Item = &'a Model>,
    id: Option<Id>,
    path: &str,
) -> Result<Picture, String> {
    let wanted = key(path);
    let mut paths = BTreeSet::new();
    for (other, photo) in photos(model) {
        let link = key(&photo.path);
        if link == wanted
            && let Some(picture) = &photo.picture
        {
            return Ok(picture.clone());
        }
        if Some(other) != id {
            paths.insert(link);
        }
    }
    if paths.len() >= MAX_IMAGES && !paths.contains(&wanted) {
        return Err(format!("a project can use up to {MAX_IMAGES} linked photos"));
    }

    // Undo snapshots share picture allocations. Charge each buffer once, including pictures that
    // disappeared from the live project but can still come back through the history.
    let mut seen = BTreeSet::new();
    let used = std::iter::once(model)
        .chain(history)
        .flat_map(photos)
        .filter_map(|(_, a)| a.picture.as_ref())
        .filter(|p| seen.insert(p.file().as_ptr() as usize))
        .fold(0usize, |total, p| total.saturating_add(bytes(p)));
    load_within(project, path, MAX_PHOTO_BYTES.saturating_sub(used))
}

/// A folder change resolves the live model first. Its history shares the same buffered files and
/// cannot bring back a picture from before the folder changed.
#[derive(Default)]
pub(crate) struct Resolved {
    files: BTreeMap<String, Result<Picture, String>>,
    used: usize,
}

impl Resolved {
    pub(crate) fn bind(&mut self, model: &mut Arc<Model>, project: &Path, report: bool) -> Vec<Value> {
        let mut loaded = BTreeSet::new();
        let mut failed = Vec::new();
        for id in model.rare("faceimage") {
            let Some(Element::FaceImage(a)) = model.elements.get(id) else { continue };
            let mut next = a.clone();
            next.picture = None;
            let path = key(&a.path);
            let result = if loaded.len() == MAX_IMAGES && !loaded.contains(&path) {
                Err(format!("a project can use up to {MAX_IMAGES} linked photos"))
            } else {
                self.picture(project, &path, &a.path).and_then(|picture| next.set_picture(picture))
            };
            match result {
                Ok(()) => {
                    loaded.insert(path);
                }
                Err(why) if report => failed.push(json!({"id":id,"path":a.path,"reason":why})),
                Err(_) => {}
            }
            // Even two files with identical bytes can have different buffers. On a folder change,
            // replace both so all placements in the project and history share the new allocation.
            if a.picture.is_some() || next.picture.is_some() {
                Arc::make_mut(model).elements.insert(id, Element::FaceImage(next));
            }
        }
        failed
    }

    fn picture(&mut self, project: &Path, key: &str, path: &str) -> Result<Picture, String> {
        if let Some(result) = self.files.get(key) {
            return result.clone();
        }
        if self.files.len() == MAX_READS {
            return Err(format!("up to {MAX_READS} linked paths are checked automatically"));
        }
        let result = load_within(project, path, MAX_PHOTO_BYTES.saturating_sub(self.used));
        if let Ok(picture) = &result {
            self.used += bytes(picture);
        }
        self.files.insert(key.into(), result.clone());
        result
    }
}

/// A clipboard never carries image bytes. Reuse a sidecar the destination project has already loaded.
pub(crate) fn bind_pasted(s: &mut Session, ids: &[Id]) {
    let mut wanted: BTreeSet<String> = ids
        .iter()
        .filter_map(|id| match s.model.elements.get(*id) {
            Some(Element::FaceImage(a)) => Some(key(&a.path)),
            _ => None,
        })
        .collect();
    if wanted.is_empty() {
        return;
    }
    let mut pictures = BTreeMap::new();
    for model in std::iter::once(s.model.as_ref()).chain(s.face_image_history()) {
        for (_, a) in photos(model) {
            if let Some(picture) = &a.picture {
                let path = key(&a.path);
                if wanted.remove(&path) {
                    pictures.insert(path, picture.clone());
                }
            }
        }
        if wanted.is_empty() {
            break;
        }
    }
    let model = s.model_mut();
    for id in ids {
        let Some(Element::FaceImage(a)) = model.elements.get_mut(*id) else { continue };
        if let Some(picture) = pictures.get(&key(&a.path)) {
            // A replacement may differ in size from the source. Keep invalid calibrations unresolved.
            let _ = a.set_picture(picture.clone());
        }
    }
}
