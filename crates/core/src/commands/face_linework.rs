//! Create, change, query and delete strokes drawn on a face.

use serde::Deserialize;

use super::*;
use crate::face::FaceId;
use crate::face_linework::{FaceLinework, read_curves};
use crate::graphics::Detail;

const COMMAND: &str = "face_linework";
const FIELDS: [&str; 6] = ["host", "face", "curves", "style", "fill", "detail"];

pub(super) fn run(s: &mut Session, p: &Value) -> R {
    let c = COMMAND;
    only(c, p, &["id", "host", "face", "curves", "style", "fill", "detail", "delete"])?;
    let m = &s.model;
    let id = p.get("id").map(|v| element_id(c, m, v)).transpose()?;
    let current = id
        .map(|id| match m.elements.get(id) {
            Some(Element::FaceLinework(a)) => Ok(a),
            _ => Err(bad(c, format!("element {id} is not face linework"))),
        })
        .transpose()?;
    let changed = FIELDS.iter().any(|k| p.get(k).is_some());
    if flag(c, p, "delete")? {
        let id = id.ok_or_else(|| bad(c, "deleting face linework requires its `id`"))?;
        if changed {
            return Err(bad(c, "give `id` and `delete` to delete face linework"));
        }
        return delete(s, &json!({"ids": [id]}));
    }
    if let Some((id, a)) = id.zip(current)
        && !changed
    {
        let mut out = element_json(m, id);
        out["outside"] = json!(a.outside(m));
        return Ok(out);
    }
    let required = |key| bad(c, format!("new face linework requires `{key}`"));
    let host = match p.get("host") {
        Some(v) => m.guid(element_id(c, m, v)?),
        None => current.map(|a| a.host).ok_or_else(|| required("host"))?,
    };
    let face = match p.get("face") {
        Some(v) => FaceId::deserialize(v).map_err(|_| bad(c, "`face` is exterior, interior, start, end, top, bottom or {\"side\": i}"))?,
        None => current.map(|a| a.face).ok_or_else(|| required("face"))?,
    };
    let style = match p.get("style") {
        Some(v) => library_name("style", v)?,
        None => current.map(|a| a.style.clone()).ok_or_else(|| required("style"))?,
    };
    let fill = match p.get("fill") {
        Some(Value::Null) => None,
        Some(v) => Some(library_name("fill", v)?),
        None => current.and_then(|a| a.fill.clone()),
    };
    let detail = match p.get("detail") {
        Some(v) => v.as_str().and_then(Detail::parse).ok_or_else(|| bad(c, "`detail` is coarse, medium or fine"))?,
        None => current.map_or(Detail::Coarse, |a| a.detail),
    };
    let curves = match p.get("curves") {
        Some(v) => read_curves(v).map_err(|e| bad(c, format!("`curves` must be a list of curves. {e}")))?,
        None => current.map(|a| a.curves.clone()).ok_or_else(|| required("curves"))?,
    };
    let a = FaceLinework { host, face, curves, style, fill, detail };
    let id = match id {
        Some(id) => {
            if current != Some(&a) {
                s.model_mut().elements.insert(id, Element::FaceLinework(a));
            }
            id
        }
        None => s.model_mut().insert(Element::FaceLinework(a)),
    };
    Ok(json!({"id": id}))
}

fn library_name(key: &str, v: &Value) -> Result<String, String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.chars().take(MAX_TEXT + 1).count() <= MAX_TEXT)
        .map(str::to_string)
        .ok_or_else(|| bad(COMMAND, format!("`{key}` is a name of 1 to {MAX_TEXT} characters")))
}
