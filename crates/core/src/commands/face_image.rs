//! Create, edit or query a rectified photograph on a face.

use serde::Deserialize;

use super::*;
use crate::face::FaceId;
use crate::face_image::{self, DEFAULT_OPACITY, FaceImage};

const COMMAND: &str = "face_image";
const FIELDS: [&str; 6] = ["id", "host", "face", "path", "controls", "opacity"];

pub(super) fn run(s: &mut Session, p: &Value) -> R {
    let c = COMMAND;
    only(c, p, &FIELDS)?;
    let m = &s.model;
    let id = p.get("id").map(|v| element_id(c, m, v)).transpose()?;
    let current = id
        .map(|id| match m.elements.get(id) {
            Some(Element::FaceImage(a)) => Ok(a),
            _ => Err(bad(c, format!("element {id} is not a face image"))),
        })
        .transpose()?;
    if let Some(id) = id {
        if p.get("host").is_some() || p.get("face").is_some() {
            return Err(bad(c, "`host` and `face` are only used when creating a face image"));
        }
        if ["path", "controls", "opacity"].iter().all(|key| p.get(key).is_none()) {
            return Ok(element_json(m, id));
        }
    }
    let required = |key| bad(c, format!("a new face image requires `{key}`"));
    let mut image = if let Some(a) = current {
        a.clone()
    } else {
        let host = m.guid(element_id(c, m, p.get("host").ok_or_else(|| required("host"))?)?);
        let face = FaceId::deserialize(p.get("face").ok_or_else(|| required("face"))?)
            .map_err(|_| bad(c, "`face` is exterior, interior, start, end, top, bottom or {\"side\": i}"))?;
        if m.face_chart(host, face).is_none() {
            return Err(bad(c, "the host has no such face"));
        }
        for key in ["path", "controls"] {
            if p.get(key).is_none() {
                return Err(required(key));
            }
        }
        FaceImage { host, face, path: String::new(), controls: Vec::new(), opacity: DEFAULT_OPACITY, picture: None }
    };
    if let Some(v) = p.get("controls") {
        image.controls = face_image::controls(v).map_err(|e| bad(c, format!("`controls`: {e}")))?;
    }
    if let Some(v) = p.get("opacity") {
        image.opacity = v.as_f64().filter(|x| (0.0..=1.0).contains(x)).ok_or_else(|| bad(c, "`opacity` is a number between 0 and 1"))?;
    }
    if let Some(v) = p.get("path") {
        let path = v.as_str().ok_or_else(|| bad(c, "`path` is the photo path relative to the project folder"))?;
        let project = s.path.as_deref().ok_or_else(|| bad(c, "save the project before adding a face image"))?;
        if !crate::survey_area::photo_path(path) {
            return Err(bad(c, "`path` must be a relative path inside the project folder"));
        }
        let picture = crate::face_image_links::for_command(project, m, s.face_image_history(), id, path).map_err(|e| bad(c, e))?;
        image.path = path.into();
        image.set_picture(picture).map_err(|e| bad(c, e))?;
    }
    let conflict = image.conflict(m);
    let id = match id {
        Some(id) => {
            if current != Some(&image) {
                s.model_mut().elements.insert(id, Element::FaceImage(image));
            }
            id
        }
        None => s.model_mut().insert(Element::FaceImage(image)),
    };
    Ok(json!({"id": id, "conflict": conflict}))
}
